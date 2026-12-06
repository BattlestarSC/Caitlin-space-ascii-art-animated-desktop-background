# Other Wayland compositors (sway, river, niri, labwc, Wayfire …)

Any compositor that implements **wlr-layer-shell** runs animated-space-background exactly like Hyprland does: as a background layer, one surface per output, with the screensaver as an overlay layer. Only how you autostart it differs.

> **Status.** Tested in CI with headless sway: wallpaper, multiple outputs, hot-plug, fractional scale and the screensaver. The other compositors are expected to work because they implement the same protocol, but they are untested.

First stop any other wallpaper program (swaybg, swww, wpaperd, …), since it draws on the same layer. Then add the autostart line for your compositor:

| Compositor | Autostart |
|---|---|
| sway | in `~/.config/sway/config`: `exec animated-space-background run` (remove `output * bg …` lines; they start swaybg) |
| river | in `~/.config/river/init`: `riverctl spawn "animated-space-background run"` |
| niri | in `~/.config/niri/config.kdl`: `spawn-at-startup "animated-space-background" "run"` |
| labwc | in `~/.config/labwc/autostart`: `animated-space-background run &` |
| Wayfire | in `wayfire.ini`, `[autostart]` section: `quasar = animated-space-background run` (and disable the `background` plugin) |
| systemd-managed session (one that activates `graphical-session.target`, e.g. under uwsm) | `systemctl --user enable --now animated-space-background.service` |

Lock screens:

- **swaylock** can't animate. Lock with the current frame as a static image: `swaylock -i "$(animated-space-background frame --size auto)"`. `auto` renders at the size of the largest connected monitor.
- **hyprlock** also runs on other compositors; see the hyprlock section of [hyprland.md](hyprland.md).

Screensaver with **swayidle**:

```bash
swayidle -w timeout 300 'animated-space-background screensaver' resume "pkill -TERM -f '^([^ ]*/)?animated-space-background screensaver'"
```

On these compositors, `animated-space-background enable` only marks you as opted in, asks classic or real, and starts the wallpaper. It does not edit any configuration.

For settings, see [configuration.md](configuration.md). Problems: see [troubleshooting.md](troubleshooting.md); the Hyprland guide's [troubleshooting table](hyprland.md#12-troubleshooting) also applies, since the wallpaper works the same way.
