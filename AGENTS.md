# AGENTS.md: animated-space-background

Instructions for coding agents and human contributors working in this repository. `CLAUDE.md` imports this file; keep project rules here, in one place.

## 0. Status: read this first

This repository is a **fork** of `quasar-earth` 0.2.7 (`BattlestarSC/animated-ascii-earth-background`), copied on 2026-12-05 without the Gentoo packaging, renamed **`animated-space-background`** and relicensed **CC0-1.0** for its first release, 0.1.0 (owner's decisions, 2026-12-06).

- **Code.** `src/`, `integrations/`, `packaging/`, `tools/` and `docs/setup/` are the upstream code and guides, renamed: the binary, crate, packages, GNOME extension UUID (`animated-space-background@battlestarsc.github.io`), Plasma plugin ID (`com.github.battlestarsc.animatedspacebackground`), units, config/runtime/cache/`/var/lib` paths and `WALLPAPER_MARK` are all `animated-space-background`, so it installs next to upstream. "quasar-earth" now means only upstream, and `quasar-ascii-earth/` (the parity reference) keeps its name.
- **Scene.** The owner approved **concept B plus the station** on 2026-12-05. It is implemented in `src/scene/planet.rs` and is the default (`[scene] kind = "planet"`). The inherited Earth scene stays selectable (`kind = "earth"`): it is the static-parity reference (`render --static` always draws it) and its Earth-only features are open item 5. `concept/concept.py` is now only the design sketch.
- **Solar flares** (owner's request, 2026-12-05): `fetch-flares` reads NASA DONKI through `curl` into a cache; the planet draws aurorae from it (`src/flares.rs`). The owner asked for **more frequent** aurorae: hence C class and the whole Earth-facing disk by default, and long display windows.
- **Where rules apply.** The inherited invariants in §2 and the platform knowledge in §6 describe the inherited code and stay binding while that code is here. §2 marks which invariants are tied to the Earth scene and will be re-targeted.

## 1. What this project is

An **animated ASCII-art wallpaper, lock-screen background and screensaver**. It renders with the same text-conversion method and Quasar palette as upstream `quasar-earth`, but shows a different image: a **blue, Saturn-like ringed planet** with moons, occasional comets and an optional von Braun ring station.

### Goals (owner's requirements and decisions, 2026-12-05)

1. **Same method and style.** Every frame is one printable-ASCII glyph per cell, chosen from the same density ramp `ALPHABET = " .,:;-~=+*oxX%#@"`, in a colour mixed only from Quasar tokens (`quasar-theme-spec.md`) over `crust` `#0F0E14`, drawn in DejaVu Sans Mono Bold. No bitmaps, gradients or painted layers. The shading style carries over from `generate.py`: parallel sun, Lambert^0.6, a faint purple-tinted night side, a cyan scattering rim and hash jitter.
2. **Scene: concept B plus the station** (decided). As built in `src/scene/planet.rs`:
   - a blue gas giant with clear icy rings, low left and cropped, taking **most of the display**; ring and moon shadows;
   - **gas bands that move slowly and procedurally**: zonal winds by latitude, turbulence that evolves (cross-faded 3 h generations, so shear never piles up), long-lived ovals and small storms that form and fade;
   - three moons near the ring plane, passing in front of and behind the planet;
   - **comets**, infrequent (about one per 3–5 h, 4–6 min each);
   - **behind a flag** (`[scene] station`, default off): the **von Braun / Bonestell 1952** wheel station on a track in the open sky below the rings, dipping behind the planet; while it is on, a **ferry docks, waits and undocks**, flying in from and out to off screen, **1–3 times per UTC day at random** (a pure function of the day);
   - **aurorae for real solar flares** (§6 "Solar flares").
3. **Motion** (decided): **like the Earth version**. The camera orbit of the Earth scene (92 min) drives a slow change of ring opening (13 ± 4°) and roll, a small drift of the planet across the screen, and the star field. The planet spins in 80 min (`spin_minutes`). **The sun is the Earth scene's sun**: the classic swing, or in real mode the real subsolar point as seen from the Earth scene's camera.
4. **Primary target: Linux Mint, Cinnamon edition, current release, x86_64.** See §6 "Linux Mint / Cinnamon". Mint has historically defaulted to an **X11** session, while the inherited code is Wayland-only. How to animate on Cinnamon is **open item 3**: it decides the architecture.
5. **Dropped:** Gentoo (ebuilds, CI job, docs).
6. **Inherited and still present, but their status is not decided (open item 4):** GNOME 47–50 extension, KDE Plasma 6 plugin, Hyprland/wlroots layer-shell daemon, the EL 9/10 RPMs and the Debian/Ubuntu debs.
7. **Carried over unchanged unless the owner says otherwise:** any resolution up to 16K and up to 8 monitors with the grid fixed at ~426×127 cells; SDR/HDR (highlights only); SELinux enforcing with no policy module; low resource use; no network in the wallpaper processes; no GPU context in the daemon.

### Non-goals

- Gentoo.
- Non-x86_64 architectures.
- A GPU rendering context in the daemon.
- Network access in the wallpaper processes.
- **X11** was a non-goal upstream. The owner asked for **an X11 version** for users who keep X11 Cinnamon, and for an interactive Mint installer that can switch the default session to Wayland Cinnamon without changing user settings (§9 item 3). Design: `docs/design/mint-cinnamon.md`.
- The upstream non-goal on editing the user's own config files, and its owner-requested exceptions (KDE kscreenlocker/PowerDevil keys, GNOME dconf keys; backed up and restored by a 3-way merge), stay in force for the inherited code. Any Cinnamon equivalent (`org.cinnamon.*` gsettings) needs the same treatment: backup, manifest and 3-way restore.

## 2. Hard invariants: do not break these

These hold for the code as it stands. Rows marked **(Earth scene)** are tied to the inherited scene. They stay enforced, and CI stays green, until the new scene replaces `src/scene/`; the same change re-targets them (open item 7). Every other row carries over to the new scene.

| Invariant | How it is enforced |
|---|---|
| **(Earth scene)** **Static parity** with `generate.py` (cell-exact TXT/ANSI/JSON, pixel-exact PNG under Pillow 13.0.0 + raqm) | CI `rust` job: `render --static`, then `cmp` against `quasar-ascii-earth/rendered/` and a fresh `generate.py` run |
| **The scene is a pure function of time**: `grid = S(t, params, layout)` in `src/scene/mod.rs`; the only other inputs are cached files (Earth real-mode clouds, the flare list), keyed by generation. Every presenter evaluates the same function and never shares state with another. | Determinism tests in `scene/mod.rs` (`matrix_tests`, `planet_tests`) |
| **(Planet scene)** Ferry visits: 1–3 per UTC day, never overlapping, never crossing midnight; comets rare and brief; station track stays in the open sky; aurorae only while a flare is active | `planet::tests`, `planet_tests`, `flares::tests` |
| **(Earth scene)** At `t = DEFAULT_EPOCH` (2026-11-11T00:00:00Z), the animated view equals the original Earth view and lighting | Scene tests |
| Grid size is ~426×127 cells at **every** resolution: the font scales with output height, so compute cost does not grow with resolution | Layout tests over 16 resolutions, 1280×720 to 15360×8640 |
| Partial (damage) repaint is **byte-identical** to full repaint | `raster::partial_equals_full` |
| **(Earth scene; must be re-decided for cinnamon-screensaver)** The Moon never enters the lock-screen controls column (x 58–84 %, y 33–72 %) while `reserve_controls` is on | Layout test over a full period |
| The Plasma shader output is **pixel-identical** to the CPU render, also after a daemon restart plus an atlas change | CI `plasma-shader` job (`tools/ci-plasma-check.sh`, headless sway: two phases) |
| No GPU context, no network, no system D-Bus, no `/dev/dri`, no ptrace, no execmem, no user namespaces. Data is compiled into the binary. | Review; this is what keeps SELinux policy-free |
| `unsafe` is limited to two sites: casting the shm mapping to `u32` pixels, and reading the signal self-pipe | Review; justify any new `unsafe` |
| Nothing is drawn unless it changed; nothing is drawn while invisible (frame-callback pacing) | Damage tests; `bench` |
| MSRV **1.80** (EL rust-toolset, Ubuntu `rustc-1.80`) | CI `msrv` job; `.cargo/config.toml` resolver `incompatible-rust-versions = "fallback"` |
| hyprlock defaults to **frames mode** (private). Live mode (`misc.session_lock_xray`) shows windows through the lock, so it is opt-in (`--live`) and documented with a privacy warning. | `setup.rs`, docs |
| The project is **CC0-1.0** (`LICENSE`; owner's decision, 2026-12-06). Third-party material keeps its own terms and is listed in `THIRD-PARTY-NOTICES`: vendored crates (MIT, Apache-2.0, Zlib, Unicode-3.0), EL9's bundled FreeType (FTL), Natural Earth (public domain), NASA imagery (NASA media guidelines). A new dependency or data source needs an entry there and in the package licence fields. | `LICENSE`, `THIRD-PARTY-NOTICES`, `Cargo.toml`, the RPM `License:`, `debian/copyright` |

When a change could affect rendering output, run the parity check (§4) before claiming it works.

## 3. Repository map

```
src/
  main.rs            CLI (lexopt): render, frame, term, run, enable, disable, screensaver,
                     outputs, hyprlock-config, check, bench, publish (hidden)
  scene/             time model; planet.rs (the ringed planet: bands, storms, rings,
                     moons, station + ferry, comets, aurorae; the default), earth.rs
                     (inherited globe, clouds, lighting), sky.rs (stars, twinkle,
                     Milky Way), layout.rs (grid/font size, Moon placement)
  flares.rs          NASA DONKI solar flares: `fetch-flares` via curl, cache, aurora
                     strength as a pure function of time
  palette.rs         Quasar palette and shading ramps (from generate.py)
  noise.rs geo.rs    value noise, land/lake lookup (data/land_mask.png)
  pyrand.rs          CPython `random` port (Mersenne Twister) for star placement parity
  font.rs            FreeType glyph atlas reproducing Pillow 13 + raqm placement
  grid.rs raster.rs  character grid; exact glyph blitter, damage rects
  export.rs          PNG/TXT/ANSI/HTML/JSON writers, write_atomic (O_EXCL|O_NOFOLLOW)
  frame.rs           hyprlock reload_cmd frames (alternating a/b files)
  term.rs            24-bit terminal preview
  wayland/mod.rs     presenter: wl_shm, layer-shell / xdg_toplevel / export / static
                     roles, fractional-scale + viewporter, frame callbacks
  wayland/color.rs   wp_color_management_v1, PQ/BT.2020 10-bit encoding
  gridexport.rs      Plasma grid/atlas PNG export to $XDG_RUNTIME_DIR/animated-space-background/grid
  session.rs         desktop detection, role selection
  setup.rs           enable/disable, Hyprland Lua/hyprlang snippet generation,
                     pid handling (/proc/<pid>/exe check), shell/Lua quoting
  hyprlock.rs        hyprlang subset reader + `check --hyprlock` (mirrors hyprlock's
                     monitor matching, image loading and reload_cmd handling)
  astro.rs           real mode: subsolar point, Moon phase (offline, tested on 2026 events)
  clouds.rs          real mode: GMGSI infrared -> cloud map (per-latitude baseline),
                     cache, sampling, `fetch-clouds` via curl
  kconfig.rs         KConfig INI editor: single-key set/delete, escapes, [$i], lossless
  kde.rs             KDE enable/disable (Plasma 6 and 5): parts, idle chain (kscreenlocker +
                     PowerDevil), backups + manifest + 3-way restore (shared with gnome.rs),
                     plasmashell scripting, `greeter` (root; alias `kde-greeter`: Plasma
                     Login Manager drop-in / SDDM theme.conf.user / GDM dconf keyfile)
  gnome.rs           GNOME enable/disable: extension or static background, idle chain in
                     dconf, manifest in gnome-backup/, 3-way restore
  config.rs          config.toml (serde), validation
  power.rs           battery detection (/sys/class/power_supply)
  sha256.rs          self-test hashing
  man_tests.rs       (tests only) the man pages cover every command, option and config key
  version_tests.rs   (tests only) packaging versions match Cargo.toml
data/                land_mask.png, moon_albedo.png (derived by tools/derive_data.py
                     from quasar-ascii-earth/data using the original Pillow code);
                     night_lights.png (real mode; `derive_data.py --night-lights`,
                     NASA Black Marble via GIBS)
integrations/
  gnome-shell/       GNOME 47–50 extension: spawns the daemon as a Meta.WaylandClient,
                     clones its window into the background actors
  plasma/            Plasma 6 wallpaper plugin: QML + ShaderEffect (ascii.frag -> .qsb)
  hyprland/          animated-space-background.lua, hyprland.lua.example, legacy .conf, hyprlock,
                     hypridle examples
  xdg/ systemd/      autostart entry (run --autostart), optional user unit,
                     animated-space-background-clouds.{service,timer} (real-mode download, opt-in)
packaging/           rpm/animated-space-background.spec, debian/, make-release-tarball.sh (vendored
                     crates), build-deb.sh (Gentoo was dropped in this fork)
docs/                man/ (animated-space-background.1, animated-space-background-config.5, animated-space-background-setup.7;
                     roff, installed by `make install-core`), setup/README.md (guide
                     index), setup/*.md (install, upgrading, per-desktop guides, real
                     mode, configuration, troubleshooting), TESTING.md,
                     config.example.toml, images/ (README previews)
concept/             concept.py: concept renders of the new scene (same glyph method; NOT
                     the renderer, NOT a parity reference). Output: docs/concept/
docs/concept/        README.md (scene concepts, open questions), contact sheet, crops
docs/design/         mint-cinnamon.md (target research and architecture options)
LICENSE              CC0 1.0; THIRD-PARTY-NOTICES: crates, FreeType, bundled data
quasar-ascii-earth/  the ORIGINAL generator, data and reference renders. Parity
                     reference: never modify.
quasar-theme-spec.md Quasar palette and design objectives (source of truth for colours)
tools/               derive_data.py, ci-plasma-check.sh, ci-hyprlock-check.sh, ci-kde-check.sh,
                     ci-gnome-check.sh,
                     bump-version.sh (every version site in one step)
tests/               empty; unit tests live in #[cfg(test)] modules under src/
```

## 4. Build, test, verify

Dependencies: Rust ≥ 1.80, FreeType ≥ 2.13 (or `--features bundled-freetype`), pkgconf, DejaVu Sans Mono. The Plasma plugin also needs `qsb` (Qt Shader Tools).

```bash
cargo fmt --check
cargo clippy --release --all-targets --locked -- -D warnings
cargo test --release --locked
cargo build --release --locked
make lint-man                          # needs mandoc; CI also runs groff -ww
make && sudo make install              # binary + Plasma shader; split: install-core install-hyprland ...
```

**Parity check.** It needs Pillow **13.0.0** with raqm. raqm needs `libfribidi0` at runtime; without it Pillow silently falls back to basic layout and produces 480 columns instead of 426.

```bash
python3 -m venv /tmp/venv && /tmp/venv/bin/pip install pillow==13.0.0
/tmp/venv/bin/python -c 'from PIL import features; assert features.check("raqm")'
./target/release/animated-space-background render --static --output-dir /tmp/r
cmp /tmp/r/animated-space-background.txt quasar-ascii-earth/rendered/quasar-earth-moon.txt
(cd quasar-ascii-earth && /tmp/venv/bin/python generate.py --output-dir /tmp/py)
cmp /tmp/r/animated-space-background.ansi /tmp/py/quasar-earth-moon.ansi
# The PNGs must also match exactly; see the "Static render" step in .github/workflows/ci.yml
```

Other useful commands:

```bash
./target/release/animated-space-background check                 # config, font, chosen role, self-test
./target/release/animated-space-background bench --size 3840x2160
./target/release/animated-space-background term                  # animation in a truecolor terminal
./target/release/animated-space-background render --time <unix> --width 7680 --height 4320
tools/ci-plasma-check.sh                           # Plasma plugin vs CPU, headless sway
tools/ci-kde-check.sh target/release/animated-space-background  # KDE (Plasma 6 and 5) enable/disable; --system
                                                   # also runs the root greeter helper (throwaway VM only)
tools/ci-gnome-check.sh target/release/animated-space-background # GNOME enable/disable on real dconf; --system
                                                   # also GDM (Ubuntu and EL layouts; throwaway VM only)
```

Packages: build them locally only in containers (Docker `almalinux:9|10`, `ubuntu:24.04|26.04`, `debian:13`). The exact steps are in `.github/workflows/ci.yml` and `docs/setup/install.md`.

### Verification discipline

- **Do not claim something is "verified", "fixed" or "working" without evidence.** For CI-affecting changes that evidence is a green GitHub Actions run on the pushed commit, checked through the API. Local success is not enough: CI has caught failures that passed locally (Pillow fallback layout, EL10 empty debugsource, EL9 FreeType 2.10).
- Say what was *not* tested. The desktop behaviours in `docs/TESTING.md` § "Manual checklist" cannot run in CI and have **not** been verified on real hardware. They are: real Hyprland/GNOME/KDE sessions, HDR output, SELinux targeted/MLS, and anything on Linux Mint/Cinnamon.

## 5. CI and releases

`.github/workflows/ci.yml` runs on pushes to `main`, PRs, manual dispatch, and `workflow_call` with an optional `ref` input. Pushes to work branches run nothing until a PR exists: batch commits, and expect CI from the PR. The repository is public (2026-12-06), so standard GitHub-hosted runners cost no minutes; before that, minutes ran out and jobs were refused at start with a billing message, which is not a test failure.

| Job | What it checks |
|---|---|
| `rust` | fmt, clippy `-D warnings`, tests, parity; KDE `enable`/`disable` (Plasma 6 and 5) end to end with a stubbed session, plus the root login-screen helper against fake SDDM / Plasma Login Manager setups (`tools/ci-kde-check.sh --system`); GNOME `enable`/`disable` on a real dconf service and GNOME's schemas, plus GDM keyfiles compiled into real databases (`tools/ci-gnome-check.sh --system`) |
| `msrv` | builds with 1.80, plain and with `bundled-freetype` |
| `tarball` | vendored source tarball → artifact `animated-space-background-source` |
| `deb` | Ubuntu 24.04 / 26.04, Debian 13: build **one** deb with every integration, install, smoke test → `animated-space-background-deb-<distro>` |
| `mint` | the Ubuntu 24.04 deb on Linux Mint 22.3 (the Mint team's `linuxmintd/mint22.3-amd64` image; Mint 23 joins when its image is rebuilt for the release: the pre-release image's `alfa` repository is gone, 404, 2026-12-06): install from Mint's apt sources, `check`, then the X11 presenter under Xvfb with `XDG_CURRENT_DESKTOP=X-Cinnamon` (plan X11, a `_NET_WM_WINDOW_TYPE_DESKTOP` window), remove. No Cinnamon/Muffin runs here. |
| `rpm` | AlmaLinux 9/10, Rocky 9, CentOS Stream 10 → `animated-space-background-rpm-<distro>` |
| `plasma-shader` | GPU vs CPU pixel identity; `tools/ci-hyprlock-check.sh` (hyprlock setup and `check --hyprlock`) |

**This repository uses SHA-256 object IDs** (64-digit commit hashes; `extensions.objectformat = sha256`). Both workflows set `GIT_DEFAULT_HASH: sha256` so that `actions/checkout`'s `git init` can fetch them; removing it breaks every job at checkout. Any tool that assumes 40-digit SHA-1 hashes will break here too.

`.github/workflows/release.yml`:

- **Triggers:** a `v*` tag push (including a release created in the web UI), or a manual run started **from the tag** ("Use workflow from" → Tags). A manual run from a branch is refused: a branch's newer CI would test the older tagged source (release run 3 failed that way). (Upstream's tags before its 0.1.1 had no manual trigger; this fork starts at 0.1.0 with it.)
- **Steps:**
  1. Checks the tag against `Cargo.toml` **at the tagged commit**.
  2. Runs the whole CI on that tag.
  3. Uploads the AlmaLinux 9/10 RPMs (no debuginfo), the three distros' debs, the tarball and `SHA256SUMS` to the release.
- **Behaviour on an existing release:** it uploads to it (`--clobber`) and keeps the author's text above a marker comment.
- **Permissions:** only the `publish` job has `contents: write`.

### Version bump checklist (all must match before tagging)

Run `tools/bump-version.sh X.Y.Z "changelog line"`: it updates every site below in one step. `src/version_tests.rs` (`cargo test`) fails if the spec, debian/changelog, Plasma metadata disagree with `Cargo.toml`, and `man_tests` checks the `.TH` lines. Editing only `Cargo.toml`, for example in the web UI, breaks every `--locked` build: `Cargo.lock` must change with it (v0.2.4 failed this way).


- `Cargo.toml` `version`, then `cargo update -p animated-space-background` to refresh `Cargo.lock`.
- `packaging/rpm/animated-space-background.spec`: `Version:` and a `%changelog` entry.
- `packaging/debian/changelog`: a new top entry.
- `integrations/plasma/.../metadata.json`: `"Version"`.
- `docs/setup/install.md`: the example file names.
- `docs/man/*`: the version in each `.TH` line (`cargo test` fails until it matches `Cargo.toml`); update the date there too.

## 6. Platform knowledge (hard-won; check before "fixing")

### Linux Mint / Cinnamon (primary target; research of 2026-12-05, nothing run on Mint yet)

These are facts from release coverage and Muffin's public source, not from a Mint machine. Re-check them before relying on any of them.

- **Releases:**
  - **Linux Mint 22.3 "Zena"** is the current stable release as of 2026-12-05. It is based on Ubuntu 24.04 and ships Cinnamon 6.6. Its Cinnamon Wayland session is still *experimental*, and X11 is the default.
  - **Linux Mint 23** is based on Ubuntu 26.04 and ships Cinnamon 6.8. On 2026-12-05 only pre-release ("Alfa") coverage was found; it is expected around Christmas 2026. Mint's June 2026 update says the Wayland session is no longer experimental, X11 stays fully supported, and whether Wayland becomes the default is undecided.
  - **"Current Mint" is therefore ambiguous for the next few weeks.** Target Mint 23 (owner to confirm, open item 3) and keep 22.3 working at least through the static fallback.
- **Muffin** (Cinnamon's compositor, a Mutter fork) **implements `zwlr_layer_shell_v1` on master.**
  - Evidence: `src/wayland/meta-wayland-layer-shell.c`, including `wlr-layer-shell-unstable-v1-server-protocol.h`. The first commit is "Support wlr-layer-shell-protocol. (#803)", 2026-03-02. "Protocol conformance fixes, v5, …" followed on 2026-08-12, and HiDPI scaling of layer surfaces also on 2026-08-12. Master's version-bump commits had reached 6.8.6 on 2026-11-20.
  - `src/wayland/meta-wayland-fractional-scale.c` exists too.
  - **Not confirmed:** which release first ships layer-shell (probably 6.8, so Mint 23: an inference), and whether `wp_viewporter` and `wp_color_management_v1` are supported.
- **What the code does on Cinnamon now** (2026-12-06):
  - `session::detect()` recognises `X-Cinnamon`: **X11** (no `WAYLAND_DISPLAY`, `DISPLAY` set) → `Plan::X11`, the X11 presenter (`src/x11.rs`); **Wayland** → `Plan::Layer`, the layer-shell daemon (Muffin 6.8 has wlr-layer-shell; **untested on Muffin**).
  - `src/x11.rs`: one `_NET_WM_WINDOW_TYPE_DESKTOP` window per RandR monitor (sticky, below, skip taskbar/pager, no decorations, **empty input shape** through XFIXES), asked to the bottom of the desktop layer so `nemo-desktop`'s transparent icon window stays above. Pixels go by core `PutImage` (no MIT-SHM: no shared mapping, no new `unsafe`), damage merged per cell row. Pauses while DPMS is off; no frame callbacks on X11, so it keeps ticking behind full-screen windows. **Monitor changes:** it subscribes to RandR screen, CRTC and output events and also re-reads the monitor list every 5 s (`MONITOR_CHECK_SECS`), because not every layout change sends an event (`xrandr --setmonitor` sends none) and Cinnamon may apply its layout just after autostart started the daemon; the CI `mint` job tests this with `--setmonitor`. Keep the re-check. Under Xvfb (no window manager) it draws correctly; ~10 MB per foreground step at 2560×1440 (the planet re-shades every `earth_step`), ~20 kB per tick otherwise. **Stacking under Muffin with nemo-desktop is untested.**
  - `enable` asks on **every** desktop (planet scene) whether to show the station (`cinnamon::station_step`, `[scene] station`; a change SIGHUPs running daemons at once, since 0.1.1). On Cinnamon (`src/cinnamon.rs`) it also asks: the hourly flare download (`animated-space-background-flares.timer`), and on X11 whether to make Wayland Cinnamon the default session (`--station/--no-station`, `--flares/--no-flares`, `--wayland/--x11` answer without asking). The session switch is the root helper `session wayland|restore` (through sudo; user from `SUDO_UID`): AccountsService `SetXSession` (LightDM prefers the user's remembered session over `user-session`) plus the drop-in `/etc/lightdm/lightdm.conf.d/90-animated-space-background.conf`, recorded first in `/var/lib/animated-space-background/session-backup/manifest`, 3-way restore by `disable`. The Wayland session's name is found in `/usr/share/wayland-sessions` (prefers `cinnamon-wayland`). **Not run on Mint**; AccountsService/LightDM behaviour is from their sources and docs.
  - Still missing: a lock-screen still for cinnamon-screensaver (it shows `org.cinnamon.desktop.background`; setting that needs the gsettings backup/restore treatment and a refresher that works on X11), and any test with real Cinnamon/Muffin: the CI `mint` job covers installing on Mint images and the X11 presenter under Xvfb only.
- **Candidate architectures** (open item 3; recommendation in `docs/design/mint-cinnamon.md`):
  1. A Cinnamon extension (CJS, a gnome-shell 3.2 descendant) that expands the inherited `--role export` grid/atlas PNGs with a Clutter shader, as the Plasma plugin does. This works on X11 and Wayland alike, and the CPU-vs-GPU pixel-identity CI pattern carries over.
  2. The inherited layer-shell daemon, on Wayland sessions only.
  3. A static refresh through `org.cinnamon.desktop.background picture-uri`, in the style of GNOME ≤ 46. This works everywhere and is the fallback.
  4. An X11 desktop-window client. This needs new X11 code, conflicts with `nemo-desktop`, and is not recommended.
- **Lock screen:** `cinnamon-screensaver`. How it draws its background, whether its clock floats, where its unlock dialog sits, and the "redesigned, runs natively on both display servers" screensaver reported for Mint 23 are all **unverified**. The upstream controls-column guard (x 58–84 %) may not match it.

### Hyprland

- **≥ 0.55 uses `hyprland.lua`.** Hyprlang `exec-once` in `hyprland.conf` is ignored there.
  - Autostart: `hl.on("hyprland.start", …)`.
  - Rules: `hl.layer_rule{…}`.
  - Options: `hl.config({ misc = {…} })`.
  - The user's config loads ours with `pcall(require, "animated-space-background")`.
  - DPMS: `hyprctl dispatch 'hl.dsp.dpms({ action = "disable" })'`.
- **< 0.55** uses `integrations/hyprland/hyprland-legacy.conf.example` (`--hypr-conf`).
- **hyprlock and hypridle are still hyprlang**, even on 0.55+.
  - Frames mode: **one** `background` block with `monitor =` (empty, so every output) and `reload_cmd = animated-space-background frame --size auto` (largest connected output). **Never name outputs in the generated lock config.** The owner uses several docks plus the laptop panel, and a named block leaves every other output black. `reload_cmd`/`crossfade_time` need hyprlock ≥ 0.7.
  - Live mode uses `misc.session_lock_xray`.
  - Lock refresh (`[lock]`):
    - With `adaptive` (the default), the generated `reload_time` is 1 and `frame` gates each call. `frame::lock_rate` gives `fps` on mains with load < `load_factor` × cores, else `slow_interval`. `frame::frame_within` returns the current frame of that size when no new one is due; it costs about 2 ms.
    - hyprlock's `reload_time` is whole seconds, so `lock.fps` is capped at 1. Don't promise more in frames mode.
- **hyprlock behaviour** (read from its source; `src/hyprlock.rs` mirrors it, `check --hyprlock` tests it):
  - A `background` is created only for outputs whose port name equals `monitor`, or whose description starts with it. No match means a **black** output.
  - A `path` that cannot be loaded draws `color` (`#0F0E14`, looks black).
  - `reload_cmd` runs synchronously through `/bin/sh -c`. Empty stdout keeps the old image.
  - Images are scaled to **cover** the output (centre crop on aspect mismatch). `reload_cmd` gets no per-output context, so all outputs share one frame.
  - Widgets are sorted by `zindex` with an **unstable** sort, so overlapping blocks would need distinct `zindex` values.
  - hyprlock cannot render under headless sway without a GPU (its widgets never start). CI therefore tests our side of the chain (`tools/ci-hyprlock-check.sh`), not hyprlock's pixels.
- Generated snippets quote the binary path: shell-quoted, then Lua-quoted. Paths containing newlines are refused. Keep it that way (`setup.rs`: `sh_quote`, `lua_quote`, `exe_checked`).

### Solar flares (NASA DONKI; checked 2026-12-05)

- **Endpoint:** `https://ccmc.gsfc.nasa.gov/DONKI-API/get/FLR?startDate=YYYY-MM-DD&endDate=YYYY-MM-DD`, no key. DONKI moved there on 2026-09-30; the `api.nasa.gov/DONKI` proxy answers 404 and `kauai.ccmc.gsfc.nasa.gov` resets. The range may span at most 60 days; we fetch 7.
- **Fields used:** `flrID`, `beginTime`, `peakTime`, `submissionTime` (`"2026-12-03T05:03Z"`), `classType` (`"M1.0"`), `sourceLocation` (`"S10E90"`; empty when unknown; longitudes beyond 90 occur, e.g. `W100`, i.e. behind the limb). Entries arrive ~10 min to ~1.5 days after the flare.
- **Rules:** an event is drawn from `max(peak, submission)`, so the picture is a pure function of time and the cache. Hold 3 h (C), 8 h (M), 16 h (X), then a 90 min e-folding fade. Defaults `min_class = "C1.0"`, `max_longitude = 90`: on 55 days of real data (2026-10-10 to 2026-12-03) that gives 27 events and an aurora ~16 % of the time; M1/70° gave 14 events and ~2 %.
- DONKI lists notable flares only (about one every two days in that sample), not every GOES C-class flare. A source with every flare (NOAA SWPC GOES lists) would be much more frequent but is not NASA: owner's call.
- Network: only `fetch-flares` (a separate process running `curl`); the timer `animated-space-background-flares.timer` is opt-in like the clouds timer.

### Real mode

- Every real-mode change in `scene/` must be guarded, so classic is bit-identical. Static parity and the scene tests enforce this.
- The cloud source is the NOAA nowCOAST WMS layer `global_longwave_imagery_mosaic`: a PNG with grey plus alpha, transparent beyond about ±72.7° and white-filled (255) in gaps.
  - The S3 copy of the same data (`noaa-gmgsi-pds`) is NetCDF-4/HDF5. Don't switch to it without a reason; it would need libhdf5.
  - Mask gaps **before** downsampling.
- Cold ground looks like cloud in IR, hence the per-latitude baseline (`BASELINE_PERCENTILE`, `CLOUD_LO/HI` in `clouds.rs`). Retune these with real maps, not synthetic ones.
- The real Moon keeps its artistic track and the controls guard; only its lighting (`View::moon_sun`) is real.
- `enable` (in a terminal, without `--mode`) asks classic or real. `animated-space-background mode classic|real|toggle` switches.
  - Both go through `setup::apply_mode`. It edits only animated-space-background's own `config.toml` (`set_config_mode`), SIGHUPs verified daemons, and turns the cloud download on or off: the systemd user timer, or a printed cron line with the installed binary's path.
  - Prompts appear only when stdin and stdout are terminals (`interactive()`). Packaging hooks and scripts must never block.
- Debian: `dh_installsystemduser --no-enable`. User units are opt-in, and the cloud timer uses the network. CI asserts that installing enables nothing.

### Easter eggs (deliberately undocumented for users)

- **Visitors** (`src/scene/visitors.rs`): Sputnik 1, Hubble, the Apollo CSM, the Shuttle orbiter, Noordung's wheel station and Voyager 1 cross the sky.
  - Frequency: about once a day of screen time, plus once on each object's anniversary.
  - Every visit is a pure function of time; there are none in the epoch's window.
  - Sprites use only the atlas `ALPHABET` and palette tokens, are lit by the scene's sun, and stay out of the controls column.
  - The only user-facing trace is `[scene] visitors` (documented neutrally).
  - Every object must be public domain and office-appropriate. No franchise designs (Star Trek etc.), no agency logos, no disasters.
- **Santa's sleigh** (`src/scene/santa.rs`, planet scene; owner's request, 2026-12-06): 18–25 December (UTC), twice a day for 30 minutes, at hashed times in each half of the UTC day, riding left or right across the top sky. Deliberately huge (about half the screen wide; it may overlap the planet's top and is drawn in front). Four reindeer (the lead one's nose glows, HDR), Santa, sack, sleigh and a sparkle trail, filled by coverage into the atlas alphabet and palette tokens. Off only with `[scene] visitors = false`. Not in `--help`, the man pages or the user docs: keep it that way.
- **Hidden modes** (`scene::Mode`): `phosphor` (classic scene in monochrome GREEN) and the moments `sputnik`, `gagarin`, `earthrise`, `apollo11`, `bluemarble`.
  - A moment is real-mode lighting on that date at the current UTC time of day (`Mode::astro_time`), with synthetic clouds and its visitor every 20 min.
  - They are accepted by `--mode`, `mode = …` and `animated-space-background mode …`, but are absent from `--help`, the docs and the parse error message. Keep them that way.

### GNOME

- The extension supports 47–50 (`shell-version`).
- GNOME only discovers newly installed extensions at the next login.
- Renderer windows are hidden from Alt+Tab, the overview and app tracking **only** if `Meta.WaylandClient.owns_window()` confirms them. Never match by title alone. Prefer `/usr/bin/animated-space-background` over `PATH`.
- `session-modes` is `user`, `unlock-dialog`, `gdm`. In GDM's session (`Main.sessionMode.isGreeter`) the extension only puts `/var/lib/animated-space-background/greeter.png` behind the login dialog (a child at index 0 of the `lockDialogGroup` actor); it never spawns the renderer there.

### GNOME `enable` / `disable` (v0.2.7; facts read from gnome-shell, gnome-settings-daemon and gsettings-desktop-schemas)

- **Parts:** desktop and lock screen by default; the GDM login screen **only** with `--greeter` (owner's decision). All settings go through `dconf read/write/reset` (`gnome.rs`), recorded first in `~/.local/share/animated-space-background/gnome-backup/manifest` (same format and 3-way restore as KDE; file `dconf`, group = the schema, which must be one of `kde::SCHEMAS`). The manifest also holds `extension 0|1` (enabled before `enable`); `disable` turns the extension off only for `0`.
- **Lock model** (`screenShield.js`): at `org.gnome.desktop.session idle-delay` the shield fades to black (`STANDARD_FADE_TIME` 10 s) and locks after `max(10 s, lock-delay)`; `activate()` always fades to black, and gnome-settings-daemon blanks 30 s later (`SCREENSAVER_TIMEOUT_BLANK`). **There is no visible screensaver stage on GNOME**; `--saver-after`/`--off-after` only delay suspend. Don't claim otherwise.
- **Keys:** `idle-delay` (u, minutes × 60), `org.gnome.desktop.screensaver lock-enabled` (b), `lock-delay` (u, 0); `org.gnome.settings-daemon.plugins.power sleep-inactive-ac-timeout` (i, default 900) raised to (L+S+O+30)·60 unless `sleep-inactive-ac-type` is `'nothing'`, the timeout is 0, or already later. `--lock-after 0`: `lock-enabled false`, `idle-delay` = (S+O)·60.
- **GNOME ≤ 46:** `org.gnome.desktop.background picture-uri` (+ `picture-uri-dark` where `gsettings range` knows it, GNOME 42+) = `wallpaper-a.png`, `picture-options 'zoom'`. The refresh alternates a/b files: `Change::is_ours` treats any value containing `WALLPAPER_MARK` as ours, and a pre-existing animated-space-background value (0.2.6) is recorded as old = unset. `org.gnome.desktop.screensaver picture-uri` is unused since GNOME 3.36 and no longer set.
- **No record** (0.2.6 and older kept none on GNOME/Plasma 5): `disable` does what 0.2.6 did (extension off / still stopped) instead of refusing; those versions changed no other setting.
- dconf returns GVariant text (`uint32 900`, `true`, `'file:///…'`); `apply` stores what dconf reads back, so normalisation never breaks the "still ours" check.

### GDM login screen (v0.2.7, `greeter` as root)

- **Detection:** `display-manager.service` → `gdm.service` / `gdm3.service`.
- **Two ways** (`kde::gdm_style`):
  - **Ubuntu** (schema `com.ubuntu.login-screen` present; Ubuntu's gnome-shell patch, read by `screenShield.js`; checked in 46.0 and 50.1): `background-picture-uri='file:///var/lib/animated-space-background/greeter.png'`, `background-size='cover'`. Works on GNOME 46, needs no extension.
  - **Elsewhere, GNOME ≥ 47** (Debian 13, EL 10): `[org/gnome/shell] enabled-extensions=[our uuid, others…]`; extensions enabled by other keyfiles are kept, because a later keyfile replaces the whole key. gnome-shell has no per-mode extension gate beyond `session-modes` (checked in 46's `extensionSystem.js`).
  - EL 9 (GNOME 40, no Ubuntu patch): refused.
- **Where:** Debian/Ubuntu compile `/usr/share/gdm/dconf/*` into `/var/lib/gdm3/greeter-dconf-defaults` with `/usr/share/gdm/generate-config` (also gdm's ExecStartPre); our keyfile is `95-animated-space-background`, after `90-debian-settings` (→ `/etc/gdm3/greeter.dconf-defaults`). `dconf compile` lets the later file win (verified). EL's gdm profile has `system-db:gdm` (CentOS Stream patch `0001-data-add-system-dconf-databases-to-gdm-profile.patch`): `/etc/dconf/db/gdm.d/95-animated-space-background` + `dconf update`. Debian 13's layout is assumed to equal Ubuntu's (same packaging; its mirror was blocked here).
- GDM reads the database at its next start (reboot). The image is 0644 in a 0755 dir regardless of root's umask; the gdm user (`gdm`, Debian: `Debian-gdm`) must read it.

### KDE Plasma

- The plugin requires Plasma 6. The daemon (`--role export`) writes grid/atlas PNGs under `$XDG_RUNTIME_DIR/animated-space-background/grid`; the QML ShaderEffect expands them.
- Before the first export, the plugin shows the bundled static PNG. If the daemon dies, the last frame stays.
- **FolderListModel cannot watch a folder that does not exist yet, and never notices it appearing** (Qt 6.4 and 6.10). At every login `$XDG_RUNTIME_DIR` starts empty and plasmashell loads the wallpaper before autostart runs the daemon, and `enable` selects the plugin before it starts the daemon, so this is the normal order. `AsciiView.qml` therefore alternates the models' `folder` between `grid` and `grid/` every 3 s (`rescanSuffix`, `watchDir`) until the view is live; each change makes the models list and watch again. Never drop the rescan. `tools/ci-plasma-check.sh` phase 3 tests this order (old QML: difference 199, never live). Workaround on 0.1.0: `systemctl --user restart plasma-plasmashell`.
- **Files and naming** (`gridexport::Publisher`):
  - One `atlas-WxH.png` and `grid-WxH-SEQ.png` per distinct output **pixel size**. The plugin finds files by size only, picking the closest size to `width × devicePixelRatio`.
  - It shows the **highest** SEQ, and the publisher keeps the two highest per size.
  - SEQ therefore continues after the highest number found in the directory. Before 0.2.6 it restarted at 1, so an in-session daemon restart froze the wallpaper and deleted its own new grids. Never reset it.
- **Atlas reloads:** the atlas is rewritten in place when its pixels change (font or `font_scale` reload). The plugin reloads it through a `?v=<mtime>` query on the `Image` URL, because an unchanged URL would never reload.
- **Same-size outputs share one grid.** The first by connector name decides `font_scale` / `reserve_controls` (a log line names the outputs whose overrides lose). Publishing two layouts under one size name made the picture alternate between them.
- **HDR:** the grid carries a per-cell HDR boost, but `ascii.frag` ignores it. Plasma wallpapers are SDR (KWin maps them at the SDR brightness). HDR highlights exist only in our own Wayland presenter.
- **After changing** `gridexport.rs`, `wayland/` export code or `integrations/plasma/`, run `tools/ci-plasma-check.sh` locally (needs sway, grim, Qt 6 `qml`, Pillow).

### KDE `enable` / `disable` (v0.2.6; facts read from KDE's sources, Dec 2026)

- **Parts:** desktop, lock screen (+ idle chain), login screen. `--desktop`, `--lock-screen`, `--greeter`; none = all. Timeouts `--lock-after 15 --saver-after 10 --off-after 45` (minutes, each from the previous stage; 0 = off).
- **Backups:** `~/.local/share/animated-space-background/kde-backup/`. `<file>.before-enable` is copied once (never overwritten), and `manifest` (`kde::Manifest`) holds part / file / group / key / old / new, the desktops' old plugins, and the greeter's DM. The manifest is written **before** any file changes. Re-enable merges, keeping the first "old". Restoring everything renames the dir to `kde-backup.restored-<time>`.
- **Restore is 3-way:** a key goes back to old only if it still equals new; otherwise the user's value is kept and reported. Never copy `.before-enable` files back wholesale. No manifest → `disable` changes nothing and prints manual steps (`kde::manual_disable_help`).
- **kscreenlocker** (`kscreenlockerrc`): `[Daemon] Autolock`, `Timeout` (minutes, Double). Reload with `org.kde.screensaver /ScreenSaver org.kde.screensaver.configure`. The lock screen's LnF config is `[Greeter][LnF][General]`.
- **Breeze lock UI** (plasma-desktop `desktoppackage/contents/lockscreen/` since Plasma 6.1; plasma-workspace before): the password field fades after a hard-coded 10 s (`fadeoutTimer`).
  - **6.6+:** `hideClockWhenIdle=true` hides the clock with it. `alwaysShowClock=false` there means *never* show a clock.
  - **< 6.6:** `alwaysShowClock=false` is the hide-when-idle switch.
  - So `--saver-after` cannot be honoured as its own stage on KDE; it only shifts display-off. Don't claim otherwise.
- **PowerDevil** (`powerdevilrc`, profile groups `[AC]`, `[Battery]`, `[LowBattery]`; no battery = AC):
  - **Keys:** `[AC][Display] TurnOffDisplayWhenIdle`, `TurnOffDisplayIdleTimeoutSec` (from idle start), `TurnOffDisplayIdleTimeoutWhenLockedSec` (re-registered when the lock activates, so counted from the lock), `DimDisplayIdleTimeoutSec`; `[AC][SuspendAndShutdown] AutoSuspendIdleTimeoutSec`.
  - **AC defaults:** dim 300 s, display off 600 s, suspend 900 s. They break any longer chain, which is why `enable` changes them. Only AC is changed.
  - **Reload:** `org.kde.Solid.PowerManagement /org/kde/Solid/PowerManagement refreshStatus`.
- **Desktops:**
  - `org.kde.PlasmaShell.evaluateScript` returns the script's `print()` output, and printError text too, so parse strictly.
  - Plugin ids are validated (`[A-Za-z0-9._-]`) before going into a script.
  - The Image plugin's settings stay in the appletsrc, so switching the plugin back restores them.
- **Greeter:**
  - **Detection:** follow the `/etc/systemd/system/display-manager.service` symlink to `sddm.service` or `plasmalogin.service`; anything else is refused.
  - **Plasma Login Manager:** reads `/etc/plasmalogin.conf`, which wins over `/etc/plasmalogin.conf.d/*`, then `/usr/lib/plasmalogin/...`. We write only the drop-in `90-animated-space-background.conf` (`[Greeter] WallpaperPluginId=org.kde.image` plus `[Greeter][Wallpaper][org.kde.image][General] Image=`) and warn when the main file overrides it.
  - **SDDM:** read `[Theme] Current` / `ThemeDir` from `/usr/lib/sddm/sddm.conf.d`, then `/etc/sddm.conf.d`, then `/etc/sddm.conf` (later wins). Edit `<theme>/theme.conf.user [General] background, type`, with the backup and manifest in `/var/lib/animated-space-background/greeter-backup/`.
  - **Root side:**
    - `greeter` renders with `Config::default()`, the given mode and synthetic clouds. It reads nothing from any home directory.
    - It runs only via `sudo` from `enable`/`disable` at a terminal; otherwise it prints the command.
    - `enable`/`disable` refuse to run as root.
- **Plasma 5.27** (v0.2.7; Kubuntu 24.04): no plugin, so stills. Desktop: each desktop's plugin and Image are recorded (`desktop-image` manifest lines); the static daemon applies `plasma-apply-wallpaperimage`, and `disable` stops it first, then `restore_script5` resets only desktops whose Image contains `WALLPAPER_MARK`. Lock: `kscreenlockerrc` `[Greeter] WallpaperPlugin=org.kde.image`, `[Greeter][Wallpaper][org.kde.image][General] Image=file://…/lockscreen.png` (stable copy written by the refresh), `alwaysShowClock=false`, `[Daemon] Timeout` (Int minutes). PowerDevil 5 `powermanagementprofilesrc`, AC only: `[AC][DPMSControl] idleTime` **seconds**, `[AC][DimDisplay] idleTime` **ms**, `[AC][SuspendSession] idleTime` **ms** (+ `suspendType`); no "when locked" timer; the file is created at first login (missing → chain skipped, said so). Reload: `refreshStatus`.
- **Unverified:** no real Plasma session, SDDM or PLM was run (§4). SELinux: whether a confined DM can read `/var/lib/animated-space-background/greeter.png` is untested.

### HDR

- HDR needs `wp_color_management_v1` with parametric descriptions and 10-bit shm: GNOME 48+, Plasma 6.4+, some wlroots compositors.
- Outputs above `max_buffer_pixels` (default 8K) render at reduced scale and are upscaled by the compositor.

### Process name (since the rename)

- The kernel keeps 15 bytes of a process name, so `/proc/<pid>/comm` reads `animated-space-`. `pkill -x animated-space-background` and `pgrep animated-space-background` match **nothing** (procps warns). Docs and generated snippets use `pkill -f '^([^ ]*/)?animated-space-background (run|screensaver)'`: anchored, so it never matches a wrapping `sh -c '…'` or an editor. `setup::is_own_pid` checks `/proc/<pid>/exe` first and compares `comm` only with the truncated name.

### Packaging gotchas

- **EL9** ships FreeType 2.10, but `freetype-sys` needs ≥ 2.13. The spec builds with `--features bundled-freetype` on `rhel < 10` and adds the FTL licence and a `zlib-devel` BuildRequires.
- **EL10** produced an empty debugsource. The spec sets `CARGO_PROFILE_RELEASE_DEBUG=line-tables-only` and `STRIP=none` and lets rpm strip.
- **Ubuntu 24.04**'s default rustc is too old. Use `cargo-1.80`/`rustc-1.80` (`CARGO=cargo-1.80 packaging/build-deb.sh`). Its GNOME 46 / Plasma 5.27 packages intentionally do not install; the main and Hyprland packages do.
- **Debian `dh_clean`** deletes `Cargo.toml.orig` inside `vendor/`, which breaks checksums. `override_dh_clean: dh_clean -XCargo.toml.orig`. The autotools helpers are also overridden.
- **`cargo vendor --quiet`** suppresses its config snippet. `make-release-tarball.sh` writes the vendored-sources config explicitly.

## 7. Security model

The full threat model and November 2026 review are in `docs/TESTING.md` § "Security notes". Rules to preserve:

- It is a single-user desktop program running in the user's own SELinux domain. It has no setuid parts and no network code.
- **The one privileged path** is the opt-in login-screen helper `animated-space-background greeter` (`kde-greeter` is its 0.2.6 alias).
  - **How it starts:** only through `sudo`, from `enable`/`disable` at a terminal.
  - **What it reads:** compiled-in data and root-owned config only; nothing from `$HOME`.
  - **What it writes:** only `/var/lib/animated-space-background/`, `/etc/plasmalogin.conf.d/90-animated-space-background.conf` or the GDM keyfile `/usr/share/gdm/dconf/95-animated-space-background` / `/etc/dconf/db/gdm.d/95-animated-space-background` (each only if it carries our marker), or the current SDDM theme's `theme.conf.user`. **What it runs:** GDM's own `/usr/share/gdm/generate-config` or `dconf update`.
  - Keep it that narrow.
- **The second privileged path** (2026-12-06) is the Cinnamon session helper `animated-space-background session wayland|restore`: only through `sudo` from `enable`/`disable`; the user comes from `SUDO_UID`, never an argument; it writes only `/var/lib/animated-space-background/session-backup/` and `/etc/lightdm/lightdm.conf.d/90-animated-space-background.conf` (only if absent or carrying our marker); it runs only `busctl --system` for AccountsService `XSession` of that user, with session names restricted to `[A-Za-z0-9._-]`. This is the only system-bus use, and it is in a setup command, not a wallpaper process.
- Runtime files live in `$XDG_RUNTIME_DIR/animated-space-background` (mode 0700) and `~/.local/share/animated-space-background`. Writes go through `export::write_atomic`, which uses a random temp name with `O_EXCL|O_NOFOLLOW`.
- Signal a process from a pid file only if `/proc/<pid>/exe` is the animated-space-background binary.
- Validate compositor-provided sizes (`MAX_SIDE = 16384`, unless scaled through `wp_viewporter`) before any buffer arithmetic.
- In CI, only the release `publish` job may have write permission. Never add secrets to CI.

## 8. Conventions

- **Rust:** `rustfmt.toml` (`max_width = 120`), clippy clean with `-D warnings`, `--locked` everywhere. Add dependencies sparingly, and only if they build with Rust 1.80 and are packaged-friendly (vendorable, permissive licence).
- **Data:** never edit `quasar-ascii-earth/`. The one exception is privacy redaction in files that are not parity inputs (`README.txt`, `hyprlock.conf`); update `quasar-ascii-earth/SHA256SUMS` to match. Regenerate `data/*.png` only through `tools/derive_data.py`.
- **Privacy:**
  - Tracked files must not contain personal usernames, concrete home paths, hostnames or personal email addresses. Use `~`, `$HOME` or a `<user>` placeholder.
  - The only identity allowed in the tree is the GitHub handle, in repository URLs, the GNOME/Plasma IDs and the copyright line. Contact addresses use the handle's `users.noreply.github.com` address.
  - CI's `rust` job fails on any `/home/<name>/` or `/Users/<name>/` path.
- **Colours:** use the exact tokens from `quasar-theme-spec.md` / `palette.rs`; never approximate.
- **Docs:** when behaviour, commands, config keys or supported versions change, update `README.md`, the matching `docs/setup/*.md`, `docs/config.example.toml` and `docs/setup/configuration.md` in the same change.
  - A change that needs users to re-run something after upgrading (e.g. `hyprlock-config --write`) gets a section in `docs/setup/upgrading.md`.
  - New log locations or diagnostics go in `docs/setup/troubleshooting.md`.
  - `docs/setup/*.md` is installed into the packages' doc directory by glob, so new pages need no packaging change.
  - Man pages (`docs/man/`, hand-written roff) document every command, option and `config.toml` key. `src/man_tests.rs` fails `cargo test` when a command or option in `--help`, or a key in `config.rs`, is missing. A new man page needs entries in the `Makefile` (`install-core`, `lint-man`), the RPM `%files`, and `debian/animated-space-background.install`.
- **Git:**
  - Work on a feature branch and merge through a PR; don't push to `main` directly.
  - Commit messages: an imperative subject, then a body that explains *why*.
  - Don't commit `target/`, `output/`, `vendor/`, `*.qsb` or generated Plasma images (see `.gitignore`).
  - Concept renders: commit only the contact sheet and crops in `docs/concept/`. The 4K PNGs (~1.3 MB each) are reproducible with `python3 -I concept/concept.py`.
- **Config:** every `config.toml` key is optional, and the daemon reloads it on `SIGHUP`. A new key needs a default, validation in `config.rs`, and documentation.

## 9. Known open items

**Owner decisions needed** (in the order they block work):

1. **Name and rename.** Decided and done (2026-12-06): `animated-space-background`, version 0.1.0, upstream's changelog entries dropped.
2. **Licence.** Decided and done (2026-12-06): CC0-1.0 for the whole project, third-party terms in `THIRD-PARTY-NOTICES`.
3. **Mint target.** Decided (2026-12-05): an **interactive Mint installer** (`enable` on Cinnamon) asks whether to show the station and whether to make Wayland Cinnamon the default session (without changing user settings), and there is **an X11 version** for users who keep X11. Still open: Mint 23 vs 22.3 as the reference release, and the exact X11 mechanism (`docs/design/mint-cinnamon.md`; untestable here).
4. **Secondary targets:** keep the inherited GNOME, KDE and Hyprland support, or drop some. Dropping a platform is the owner's call.
5. **Earth-only features:** real mode (`astro.rs`, `clouds.rs`, `fetch-clouds`, night lights, Natural Earth/NASA data), the visitors and hidden modes, `geo.rs` and `land_mask`. These mean nothing for a fictional planet. Proposal: remove them with the scene change, and keep the visitor *mechanism* for comets and the station.
6. **Scene, remaining questions:** the lock-screen controls area (the planet scene reserves nothing yet; cinnamon-screensaver's layout is unknown), and tuning after the owner sees it move (rates, station size, ferry legibility: it is ~11 columns long at 4K).
7. **Parity reference for the planet scene:** none yet. The planet is checked by Rust tests (determinism, glyph ramp, coverage, damage) only. Proposal: a Python reference generator from `concept/concept.py` with committed reference renders, and a CI step that compares them.

**Inherited, still true:**

- The manual checklist in `docs/TESTING.md` (real Hyprland/GNOME/KDE sessions, HDR, SELinux targeted/MLS) has not been run on real hardware. **Nothing has been run on Linux Mint.**
- `tests/` is empty. Integration tests could move there.
- v0.2.7 GNOME / Plasma 5 / GDM setup: only the harnesses ran. Debian 13's GDM layout is assumed from Ubuntu's.
