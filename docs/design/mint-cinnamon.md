# Linux Mint (Cinnamon) as the primary target

Status: research of 2026-12-05; **decisions and build of 2026-12-06** in §0. Nothing here has been run on a Mint machine.

## 0. What was decided and built (2026-12-06)

The owner asked for an interactive Mint installer (station question; optionally make Wayland Cinnamon the default session without changing user settings) and for an X11 version for users who keep X11. Built:

- **X11: option D, not A.** A desktop-type window per monitor from our own process (`src/x11.rs`, the pure-Rust `x11rb`), core `PutImage` instead of MIT-SHM. It reuses the CPU renderer exactly and needs no shader inside Cinnamon, whose JS access to GLSL effects could not be confirmed (unknown 2 below). Its open risks are those listed for D: stacking against `nemo-desktop` (we ask for the bottom of the desktop layer; untested on Muffin) and bandwidth (the whole planet re-shades every `earth_step`: ~10 MB per step at 1440p over the X socket).
- **Wayland: option B**, the layer-shell daemon, untested on Muffin.
- **Installer and session switch:** `src/cinnamon.rs`; see [cinnamon.md](../setup/cinnamon.md) and AGENTS.md §6.
- **Not built:** the static/lock-screen path (option C) and a Mint CI job.


## 1. Short answer

The inherited code is Wayland-only and animates through three desktop-specific paths: the GNOME extension, the Plasma plugin and the layer-shell daemon. **Mint's Cinnamon edition defaults to X11.** On X11 the inherited code shows nothing at all. On Cinnamon 6.8's Wayland session (Mint 23), the inherited layer-shell daemon may work as it is. That is plausible from Muffin's source but untested.

**Recommendation:**

1. Build a **Cinnamon extension** that draws the scene from the daemon's existing grid/atlas export, the same design as the Plasma plugin. It is the only option that animates on **both** X11 and Wayland without new display-server code in the daemon.
2. Ship a **static refresh** through `org.cinnamon.desktop.background` as the universal fallback (Mint 22.3, extension disabled, and so on).
3. Treat the layer-shell daemon on Cinnamon Wayland as a free bonus once it has been tested on Mint 23.

## 2. Facts and their confidence

| Fact | Source | Confidence |
|---|---|---|
| Mint 22.3 "Zena" (Ubuntu 24.04 base, Cinnamon 6.6) is the current stable release; its Wayland session is experimental; X11 is the default. | Release coverage ([LinuxToday](https://www.linuxtoday.com/blog/linux-mint-22-3-zena-beta-is-available-for-download-with-cinnamon-6-6/), [gHacks](https://www.ghacks.net/2025/12/03/linux-mint-22-3-zena-to-be-released-soon/)) | High |
| Mint 23 (Ubuntu 26.04 base, Cinnamon 6.8) is not released as of 2026-12-05 (only "Alfa"-stage coverage was found); it is expected around Christmas 2026. | [Phoronix](https://www.phoronix.com/news/Mint-23-Alfa), [linuxconfig](https://linuxconfig.org/linux-mint-23-release-date-and-new-features) | Medium: re-check on [blog.linuxmint.com](https://blog.linuxmint.com/) |
| From Mint 23, the Cinnamon Wayland session is no longer "experimental", X11 stays fully supported, and the default session is undecided. | Mint's June 2026 summary, reported by [Phoronix](https://www.phoronix.com/news/LinuxMint-Cinnamon-Wayland-Good) and [heise](https://www.heise.de/en/news/Linux-Mint-23-brings-full-support-for-Wayland-11359715.html) | Medium-high |
| Muffin master implements `zwlr_layer_shell_v1` (v5 conformance) and `wp_fractional_scale_v1`. | [`src/wayland/meta-wayland-layer-shell.c`](https://github.com/linuxmint/muffin/blob/master/src/wayland/meta-wayland-layer-shell.c): first commit 2026-03-02 "Support wlr-layer-shell-protocol. (#803)", v5 fixes 2026-08-12; `meta-wayland-fractional-scale.c` | High for master. The first release that ships it was **not confirmed** (6.8 is an inference). |
| `wp_viewporter` and `wp_color_management_v1` support in Muffin. | Not found | Unknown. Our presenter needs viewporter for fractional scaling above 8K; HDR needs colour management. |
| The inherited `session::detect()` picks `Plan::Layer` for `XDG_CURRENT_DESKTOP=X-Cinnamon`. | `src/session.rs` | Certain |
| How cinnamon-screensaver draws its background; whether its clock floats; where the unlock dialog sits. | Not researched yet | Unknown |

## 3. Options

Evaluation criteria, in the owner's priority order:

1. Animates on Mint's **default** session out of the box.
2. Keeps the look exact (the same grid and glyphs as the CPU render).
3. Keeps the security model: no GPU context, network or D-Bus in the daemon; SELinux policy-free.
4. Low CPU.
5. Testable in CI.
6. Maintenance cost.

| | X11 | Wayland (6.8) | Look | CPU | CI | New code |
|---|---|---|---|---|---|---|
| **A. Cinnamon extension + export role + shader** | yes | yes | exact, if the shader is pixel-identical (the Plasma CI pattern) | low: the compositor's GPU expands a 426×127 grid | headless Cinnamon on Xvfb + llvmpipe is plausible, **unverified** | CJS extension; reuse `gridexport.rs` |
| B. Inherited layer-shell daemon | no | probably | exact | as upstream (~1 % of a core) | existing harness, but not on Muffin | none, if Muffin behaves |
| C. Static refresh via gsettings | yes | yes | exact still, no motion | negligible | easy (dconf, as `ci-gnome-check.sh`) | small: `cinnamon.rs`, modelled on `gnome.rs` |
| D. X11 desktop-type window (`_NET_WM_WINDOW_TYPE_DESKTOP`, MIT-SHM) | yes | no | exact | as upstream | Xvfb | large: an X11 client crate and stacking against `nemo-desktop`, which is also a desktop-type window |

**Why A over D:** D adds a second display-server stack to the daemon for one desktop, has to fight `nemo-desktop` for the bottom of the stack, and does nothing on Wayland. A follows a design that already exists and is CI-tested (Plasma). The extension, not our process, uses the GPU, which preserves the "no GPU context in the daemon" invariant.

## 4. Unknowns to settle before building A

They are listed in the order to check them. Each is a source read or a test in a Mint 22.3/23 VM.

1. Can a Cinnamon extension place an actor in the background layer, **below** `nemo-desktop`'s icons, on every monitor? In Cinnamon's JS, check `Main.layoutManager` and the background manager. Muffin's compositor recently re-ordered background actors below windows like nemo-desktop (2026 commits).
2. Is `Clutter.ShaderEffect` (GLSL), or an equivalent, available from CJS in Muffin's Clutter fork, and with which GLSL version? It must be able to sample two textures (grid and atlas) with `nearest` filtering.
3. How to reload a texture from a changed file cheaply (`St.TextureCache` keyed by URI vs `GdkPixbuf` → `Clutter.Image`) without leaking per-frame textures.
4. cinnamon-screensaver: is it a separate process (so the extension can't reach it)? Can its background be set (`org.cinnamon.desktop.screensaver`, or the desktop background)? If not, the lock screen gets the static still from option C.
5. Packaging: Mint is Ubuntu-based, so the inherited `.deb` packaging applies (Ubuntu 24.04 base for 22.3, 26.04 for 23). Cinnamon extensions install system-wide under `/usr/share/cinnamon/extensions/<uuid>/`.
