# Hyprland setup

This guide replaces a static wallpaper (hyprpaper, swww, swaybg, mpvpaper) with the animated Animated Space Background. It also covers the hyprlock lock screen, the hypridle screensaver, HDR, keybindings and troubleshooting.

On Hyprland, animated-space-background draws the wallpaper itself as a `wlr-layer-shell` **background layer**: one surface per monitor, CPU-rendered, idle whenever nothing shows it. There is no plugin and nothing to compile into Hyprland.

> **Status.**
>
> - **Tested in CI under headless sway:** the layer surfaces, multiple monitors, hot-plug, fractional scaling, the screensaver overlay, and the generated configs (every Lua file is syntax-checked with `luac`).
> - **hyprlock:** the setup is checked in CI by parsing it the way hyprlock 0.9 does (`tools/ci-hyprlock-check.sh`). hyprlock itself cannot render without a GPU there.
> - **Real Hyprland:** the wallpaper and hyprlock (0.9.5, laptop panel and docks) have been reported working.
> - **Not verified:** hypridle, HDR, and other Hyprland versions. The Lua API used here comes from the Hyprland wiki sources and Hyprland `main` as of November 2026.
>
> Please report anything that differs on your version ([troubleshooting](troubleshooting.md#4-reporting-a-problem)).

**Contents**

1. [Versions: Lua or hyprlang?](#1-versions-lua-or-hyprlang)
2. [Install](#2-install)
3. [Replace your static wallpaper in hyprland.lua](#3-replace-your-static-wallpaper-in-hyprlandlua)
4. [What each line does](#4-what-each-line-does)
5. [Monitors, scaling, per-monitor settings](#5-monitors-scaling-per-monitor-settings)
6. [HDR](#6-hdr)
7. [Lock screen (hyprlock)](#7-lock-screen-hyprlock)
8. [Idle, screensaver, display off (hypridle)](#8-idle-screensaver-display-off-hypridle)
9. [Keybindings](#9-keybindings)
10. [Starting with systemd / uwsm instead](#10-starting-with-systemd--uwsm-instead)
11. [Tuning](#11-tuning)
12. [Troubleshooting](#12-troubleshooting)
13. [Legacy Hyprland (< 0.55, hyprland.conf)](#13-legacy-hyprland--055-hyprlandconf)
14. [Roll back / uninstall](#14-roll-back--uninstall)

---

## 1. Versions: Lua or hyprlang?

Hyprland **0.55 and later** are configured in Lua: `~/.config/hypr/hyprland.lua` (precisely `$XDG_CONFIG_HOME/hypr/hyprland.lua`). Current Hyprland reads only that file; `hyprland.conf` is ignored.

```bash
hyprctl version          # look for the tag, e.g. v0.56.x
ls ~/.config/hypr/       # hyprland.lua and/or hyprland.conf
```

- `hyprland.lua` exists, or Hyprland ≥ 0.55: follow this guide.
- Only `hyprland.conf` on Hyprland < 0.55: follow [section 13](#13-legacy-hyprland--055-hyprlandconf).

The Hyprland *ecosystem* tools did **not** move to Lua. `hyprlock.conf`, `hypridle.conf` and `hyprpaper.conf` are still hyprlang files with `key = value` syntax and `name { … }` blocks.

## 2. Install

Install `animated-space-background` (on EL also `animated-space-background-hyprland`, the examples and snippets) for your distribution as described in [install.md](install.md). Then check:

```bash
animated-space-background check
```

It should report the DejaVu Sans Mono Bold font, `run plan for this session: Layer`, and a successful self-test render.

The examples are installed in `/usr/share/animated-space-background/hyprland/`:

| File | Purpose |
|---|---|
| `animated-space-background.lua` | the snippet loaded from `hyprland.lua` |
| `hyprland.lua.example` | an annotated excerpt of a full `hyprland.lua` |
| `hyprlock.conf.example` | lock screen with the controls placed for the artwork |
| `hypridle.conf.example` | screensaver, then lock, then display-off chain |
| `hyprland-legacy.conf.example` | Hyprland < 0.55 |

When building from source, they are in `integrations/hyprland/`.

## 3. Replace your static wallpaper in hyprland.lua

### Fast path

```bash
animated-space-background enable
```

On Hyprland this does the following, and nothing else:

- writes `~/.config/hypr/animated-space-background.lua` (section 4);
- writes `~/.config/hypr/animated-space-background-hyprlock.conf` (section 7);
- renders a first lock-screen frame (`lock.png`, at the largest monitor's size) into `~/.local/share/animated-space-background/`;
- starts the wallpaper for the current session;
- prints the remaining manual steps.

It **never edits your own** `hyprland.lua`, `hyprlock.conf` or `hypridle.conf`. Then do steps 2 to 5 below.

### Step by step

**Step 1: the snippet.** If you did not run `animated-space-background enable`:

```bash
cp /usr/share/animated-space-background/hyprland/animated-space-background.lua ~/.config/hypr/
```

**Step 2: remove the old wallpaper from autostart.** Find the `hyprland.start` handler in `hyprland.lua` and delete or comment out the wallpaper program. Before:

```lua
hl.on("hyprland.start", function()
    hl.exec_cmd("waybar")
    hl.exec_cmd("hyprpaper")
    hl.exec_cmd("hypridle")
end)
```

After:

```lua
hl.on("hyprland.start", function()
    hl.exec_cmd("waybar")
    -- hl.exec_cmd("hyprpaper")   -- replaced by animated-space-background
    hl.exec_cmd("hypridle")
end)
```

Do the same for `swww-daemon` / `swww img …`, `swaybg …`, `mpvpaper …` or `waypaper --restore`. These all draw on the same background layer as animated-space-background, and whichever maps last covers the other. Keep `hyprpaper.conf` if you want an easy way back; nothing reads it while hyprpaper is not started.

If hyprpaper is started by systemd rather than `hyprland.lua` (`systemctl --user status hyprpaper.service`), disable it there:

```bash
systemctl --user disable --now hyprpaper.service
```

**Step 3: load the snippet.** Add one line at the top level of `hyprland.lua`, anywhere, for example after your monitors:

```lua
pcall(require, "animated-space-background")
```

`require("animated-space-background")` loads `~/.config/hypr/animated-space-background.lua`; Hyprland resolves module names relative to `hyprland.lua`. Wrap it in `pcall` because a plain `require` of a missing module **stops the rest of your `hyprland.lua` from executing**. With `pcall`, removing the package or the file can never break your desktop.

If you prefer everything in one file, paste the contents of `animated-space-background.lua` into `hyprland.lua` instead. It is about 30 lines; see section 4.

**Step 4: apply it now, without logging out.**

```bash
pkill -x hyprpaper; pkill -x swww-daemon; pkill -x swaybg   # whatever you used
hyprctl reload                                              # re-reads hyprland.lua (also automatic on save)
animated-space-background run >/dev/null 2>&1 &                          # only needed if `enable` didn't start it
disown
```

`hl.on("hyprland.start", …)` runs only when Hyprland starts. A reload registers the layer rules and background colour but does not start the wallpaper, which is why the last command above is there. From the next login on, autostart handles it.

**Step 5: verify.**

```bash
hyprctl layers | grep -A3 animated-space-background     # one "animated-space-background" background layer per monitor
pgrep -af animated-space-background                     # one `animated-space-background run`
```

A complete annotated example (monitors, autostart, the require line, keybindings, optional live lock) is in `hyprland.lua.example`:

```lua
hl.monitor({ output = "DP-1", mode = "3840x2160@144", position = "0x0", scale = 1.5 })
hl.monitor({ output = "", mode = "preferred", position = "auto", scale = "auto" })

hl.on("hyprland.start", function()
    -- hl.exec_cmd("hyprpaper")              -- old static wallpaper: removed
    hl.exec_cmd("hypridle")
    hl.exec_cmd("waybar")
end)

pcall(require, "animated-space-background")
```

## 4. What each line does

This is `~/.config/hypr/animated-space-background.lua`. The version written by `enable` uses the absolute path of the installed binary.

```lua
-- Start the wallpaper once per Hyprland session.
hl.on("hyprland.start", function()
    hl.exec_cmd("animated-space-background run")
end)
```

- `hl.on("hyprland.start", fn)` runs `fn` once, when Hyprland starts.
- A top-level `hl.exec_cmd(...)` would run on **every** config reload. A second `animated-space-background run` exits immediately because there is one instance per Wayland display, but the event is the correct place.
- `hl.on` accepts any number of handlers for the same event, so this coexists with your own `hyprland.start` block.
- `hl.exec_cmd` starts the process asynchronously; no `&` is needed.

```lua
hl.layer_rule({
    name = "animated-space-background-wallpaper",
    match = { namespace = "^animated-space-background$" },
    no_anim = true,
})
hl.layer_rule({
    name = "animated-space-background-screensaver",
    match = { namespace = "^animated-space-background-screensaver$" },
    no_anim = true,
    no_screen_share = true,
})
```

- animated-space-background creates layer surfaces with fixed namespaces: `animated-space-background` (background layer, the wallpaper) and `animated-space-background-screensaver` (overlay layer). `hyprctl layers` shows them.
- `no_anim` stops Hyprland's layer open/close animation, so the wallpaper simply appears.
- `no_screen_share` keeps the screensaver out of screen shares.
- The `^…$` anchors matter because `namespace` is a regular expression: without them, `animated-space-background` would also match the screensaver.
- The wallpaper itself is deliberately *not* hidden from screen sharing. Add `no_screen_share = true` to the first rule if you want that.
- Blur is never applied to background layers unless you enable it with `blur = true`; don't, since it costs GPU time for nothing.

```lua
hl.config({
    misc = {
        disable_hyprland_logo = true,
        force_default_wallpaper = 0,
        background_color = "rgb(0F0E14)",
    },
})
```

- `disable_hyprland_logo` and `force_default_wallpaper = 0` turn off Hyprland's built-in wallpaper/logo.
- `background_color` shows the Quasar crust colour instead. That is what you see for the fraction of a second before the first frame, or if the wallpaper is stopped.
- If you already set these options, the later `hl.config` call wins. Remove the duplicates or this block.

## 5. Monitors, scaling, per-monitor settings

Nothing has to be configured per monitor:

- **Each output gets its own complete composition**, sized to that output. Glyph size scales with resolution, so the ~426×127 character grid looks the same from 1080p to 8K.
- **Hot-plugging** a monitor adds or removes a surface within a frame.
- **Fractional scaling** is handled. Each surface is rendered at the monitor's exact native pixel size through `wp_viewporter`, so `scale = 1.5` is crisp.
- **Monitors with identical resolution** share one computed frame.
- **Above 8K** (more than `max_buffer_pixels`) the image is rendered at reduced size and scaled up by Hyprland, so 16K needs ~130 MB of buffers instead of ~1 GB.

Per-monitor overrides go in `~/.config/animated-space-background/config.toml`, keyed by the monitor name from `hyprctl monitors` or `animated-space-background outputs`:

```toml
[outputs."DP-1"]
font_scale = 1.25          # coarser glyphs on this monitor
reserve_controls = false   # let the Moon use the whole sky (no lock-screen column)

[outputs."HDMI-A-1"]
enabled = false            # no wallpaper here
```

Apply changes with `pkill -HUP -f '^([^ ]*/)?animated-space-background run'`. See [configuration.md](configuration.md).

## 6. HDR

On an HDR monitor, animated-space-background tags its surface as PQ / BT.2020 and renders 10-bit. The Quasar palette stays at SDR white, so the look is unchanged. Only star twinkle peaks, a small ocean sun glint and the lit atmosphere rim go brighter, up to `hdr.highlight_nits`.

HDR in Hyprland's monitor rule:

```lua
hl.monitor({
    output = "DP-2",
    mode = "3840x2160@60",
    position = "auto-right",
    scale = 1.5,
    bitdepth = 10,        -- required for HDR
    cm = "hdr",           -- PQ / BT.2020 output (Hyprland: experimental)
    sdrbrightness = 1.2,  -- brightness of SDR content (and the Quasar palette) in HDR
})
```

Then restart the wallpaper (`pkill -f '^([^ ]*/)?animated-space-background (run|screensaver)'; animated-space-background run &`). Its log should show:

```
animated-space-background: color management: parametric=true pq=true bt2020=true 10-bit shm=true
animated-space-background: DP-2: HDR output, PQ/BT.2020 10-bit with highlights up to 400 cd/m²
```

If it says `SDR output, HDR highlights off`, or prints no colour-management line, then either the monitor isn't in HDR mode or this Hyprland build doesn't offer `wp_color_management_v1` to clients. The wallpaper still renders correctly in SDR.

`~/.config/animated-space-background/config.toml`:

```toml
[hdr]
mode = "auto"            # auto | off | force
highlight_nits = 400.0   # peak for highlights; capped at what the display reports
```

> HDR highlights have not been tested on real HDR hardware. Please report your results ([TESTING.md](../TESTING.md)).

## 7. Lock screen (hyprlock)

hyprlock is a separate program with its own `~/.config/hypr/hyprlock.conf` (hyprlang). There are two ways to show the Earth on it.

### 7a. Frames mode (default, private)

hyprlock shows an animated-space-background frame and asks for a new one every 10 seconds, with a 1-second cross-fade. Nothing from your desktop is visible.

```bash
animated-space-background hyprlock-config --write     # `animated-space-background enable` already did this
```

This writes `~/.config/hypr/animated-space-background-hyprlock.conf` with **one block for every monitor**. It names no display, so it works unchanged on the laptop panel alone, docked, on another dock, and on monitors plugged in while locked. It needs **hyprlock 0.7 or newer**, because older versions reject `reload_cmd` and `crossfade_time`.

```ini
background {
    monitor =
    path = /home/<user>/.local/share/animated-space-background/lock.png
    color = rgb(0F0E14)
    reload_time = 1
    reload_cmd = /usr/bin/animated-space-background frame --size auto
    crossfade_time = 0.5
    blur_passes = 0
}
```

| Key | Meaning |
|---|---|
| `monitor =` | empty matches every monitor. hyprlock creates a background only for monitors whose port name (`DP-1`) or description matches `monitor`, and a monitor with no match stays **black**. An empty value avoids that for any monitor set |
| `path` | a frame rendered when you ran the command, so the lock never starts blank, even right after boot |
| `reload_time = 1` | every second, hyprlock runs `reload_cmd`; `frame` decides whether there is a new frame (see *Lock screen refresh* below). With `[lock] adaptive = false` this is `slow_interval` instead |
| `reload_cmd` | `frame --size auto` renders the current frame at the size of the **largest connected monitor** into `$XDG_RUNTIME_DIR/animated-space-background/` (RAM) and prints its path for hyprlock to load. hyprlock runs it once per monitor; calls within the same animation tick reuse one render (about 0.1 s of CPU per 4K frame) |
| `crossfade_time = 0.5` | blends the old and new frame (1.0 when `adaptive = false`) |
| `blur_passes = 0` | keeps the ASCII crisp |

**Several monitors.** hyprlock cannot tell `reload_cmd` which monitor it is drawing, so every monitor shows the same frame:

- It is pixel-exact on the largest monitor.
- hyprlock scales it to **cover** each other monitor and crops any overflow evenly from the centre. A 16:10 laptop panel next to a 16:9 monitor loses about 5 % of the width on each side; the Earth stays whole.
- A portrait monitor next to landscape ones keeps only the middle of the frame.

`animated-space-background check --hyprlock` lists how the frame lands on each connected monitor.

To use it, add to `hyprlock.conf`:

```ini
source = ~/.config/hypr/animated-space-background-hyprlock.conf
```

Then **delete every other `background { … }` block** in `hyprlock.conf`. A full example with the clock, date and password field placed in the column the artwork keeps clear (around 70 % of the width, as in the original Quasar hyprlock config) is `/usr/share/animated-space-background/hyprland/hyprlock.conf.example`.

There is no need to re-run anything after changing monitors. Re-run `animated-space-background hyprlock-config --write` after changing `[lock] adaptive`, and when [upgrading](upgrading.md) says so; `check --hyprlock` tells you when. Check the setup, then lock to test:

```bash
animated-space-background check --hyprlock
loginctl lock-session      # or: hyprlock
```

`check --hyprlock` follows the same steps hyprlock does and stops at the first broken one:

1. The `source` line in `hyprlock.conf`.
2. Competing `background` blocks.
3. Whether the generated file is the stub left by `disable`.
4. That one block covers every monitor (an old per-monitor file is flagged, and fails if a connected monitor has no block).
5. Every first frame decodes as a PNG.
6. Each `reload_cmd`, run as hyprlock runs it.
7. The hyprlock version.
8. Errors that `reload_cmd` logged to `$XDG_RUNTIME_DIR/animated-space-background/frame.log`.

If rendering fails inside `reload_cmd`, `frame` prints the last good frame. The lock keeps a picture, and the error goes to that log.

#### Lock screen refresh

The `[lock]` section of `~/.config/animated-space-background/config.toml` sets how often the lock background changes:

| Situation | New frame |
|---|---|
| On mains power (or a desktop without a battery) **and** 1-minute load below `load_factor` × CPU cores (default 0.25 × cores) | `fps` per second (default 1) |
| Otherwise: on battery, or busier | every `slow_interval` seconds (default 10) |

```toml
[lock]
adaptive = true       # false: always slow_interval
fps = 1.0             # 0.1 - 1
load_factor = 0.25
slow_interval = 10.0
```

- **1 FPS is the ceiling in frames mode.** hyprlock's `reload_time` is whole seconds, so it can't reload more often. For a fully animated lock, see live mode below; it shows your windows behind the lock.
- **Cost:** hyprlock runs `frame` every second either way. A call without a new frame costs about 2 ms. A new frame is one render, about 0.1 s of CPU at 4K, and hyprlock waits for it, so input on the lock screen can pause that long once a second in the fast case. The busy and battery conditions exist so that this only happens when the machine has the room.
- After changing `[lock]`, run `animated-space-background hyprlock-config --write`. `adaptive` changes `reload_time` in the generated file, and `check --hyprlock` warns when the two disagree. `fps`, `load_factor` and `slow_interval` take effect on the next reload without regenerating.
- `animated-space-background check --hyprlock` prints the decision right now, e.g. `lock refresh now: 1.0 FPS (on mains power, load 0.40 < 0.25 × 8 cores)`.

### 7b. Live mode (opt-in): the animated wallpaper behind the lock

Hyprland can keep rendering the desktop below the lock screen (`misc.session_lock_xray`). With a transparent hyprlock background, the running wallpaper stays fully animated on the lock screen.

> **Privacy warning.** xray shows **everything** on your visible workspaces through the lock screen, including open windows, notifications and their contents. `session_lock_blur` blurs them; it does not hide them. Use this only where nobody else can see the screen. Frames mode (7a) shows nothing but the artwork.

1. In `hyprland.lua`:

   ```lua
   hl.config({ misc = { session_lock_xray = true, session_lock_blur = true } })
   ```

2. Generate the transparent background instead of frames:

   ```bash
   animated-space-background hyprlock-config --live --write
   ```

3. Keep the same `source = ~/.config/hypr/animated-space-background-hyprlock.conf` line in `hyprlock.conf`.
4. To switch back, run `animated-space-background hyprlock-config --write` and remove the `session_lock_xray` line.

`animated-space-background enable` never turns on live mode.

## 8. Idle, screensaver, display off (hypridle)

`animated-space-background screensaver` covers every monitor with the full-screen animation, as an overlay layer above windows and panels. Any key, click, scroll or deliberate mouse movement dismisses it. Input right after it appears is ignored (1.5 s for the mouse, 0.5 s for the keyboard), so a keypress or a nudge of the mouse that coincides with the timeout doesn't end it at once.

A complete `~/.config/hypr/hypridle.conf` (hyprlang) is in `/usr/share/animated-space-background/hyprland/hypridle.conf.example`:

```ini
general {
    lock_cmd = pidof hyprlock || hyprlock
    before_sleep_cmd = loginctl lock-session
    after_sleep_cmd = hyprctl dispatch 'hl.dsp.dpms({ action = "enable" })'
}

listener {                       # 1. screensaver after 5 min
    timeout = 300
    on-timeout = animated-space-background screensaver
    on-resume = pkill -TERM -f '^([^ ]*/)?animated-space-background screensaver'
}

listener {                       # 2. lock after 10 min
    timeout = 600
    on-timeout = loginctl lock-session
}

listener {                       # 3. displays off after 15 min
    timeout = 900
    on-timeout = hyprctl dispatch 'hl.dsp.dpms({ action = "disable" })'
    on-resume = hyprctl dispatch 'hl.dsp.dpms({ action = "enable" })'
}
```

Notes:

- Start hypridle from `hyprland.lua`: put `hl.exec_cmd("hypridle")` in your `hyprland.start` handler.
- Listeners fire in timeout order. hyprlock (step 2) covers the screensaver; the session-lock surface is above all layers.
- `hyprctl dispatch` on Hyprland ≥ 0.55 takes a Lua dispatcher expression. Older versions use `hyprctl dispatch dpms off|on`.
- While displays are off, animated-space-background does no work: Hyprland stops frame callbacks.
- Don't want the screensaver while media plays? hypridle honours idle inhibitors from browsers and players by default. You can also gate it with `condition_cmd` (see the hypridle wiki).

**Changing the timings.** Each `timeout` is in seconds of inactivity, counted from your last input, not from the previous step. For example, to keep the lock screen visible longer before the displays turn off, raise listener 3's `timeout` (`900` = 15 min). Keep the timeouts in increasing order (screensaver < lock < displays off), or a later step can fire first. Restart hypridle to apply: `pkill -x hypridle; hypridle & disown`.

## 9. Keybindings

From `hyprland.lua.example`:

```lua
local mainMod = "SUPER"
-- Restart the wallpaper (after upgrading, or if it was stopped).
hl.bind(mainMod .. " + SHIFT + W", hl.dsp.exec_cmd([[sh -c "pkill -f '^([^ ]*/)?animated-space-background (run|screensaver)'; animated-space-background run"]]))
-- Re-read ~/.config/animated-space-background/config.toml.
hl.bind(mainMod .. " + ALT + W", hl.dsp.exec_cmd([[pkill -HUP -f '^([^ ]*/)?animated-space-background run']]))
-- Screensaver now.
hl.bind(mainMod .. " + CTRL + W", hl.dsp.exec_cmd("animated-space-background screensaver"))
-- Lock now (runs hypridle's lock_cmd -> hyprlock).
hl.bind(mainMod .. " + L", hl.dsp.exec_cmd("loginctl lock-session"))
```

`pkill -f '^([^ ]*/)?animated-space-background (run|screensaver)'` matches every animated-space-background process (wallpaper and screensaver), which is what a restart wants.

## 10. Starting with systemd / uwsm instead

If your session is managed by uwsm or systemd, start the wallpaper as a user service instead of `hyprland.start`:

```bash
systemctl --user enable --now animated-space-background.service
```

Then remove the `hl.on("hyprland.start", …)` block from `animated-space-background.lua`, or delete that file's autostart part. Running both is harmless (single instance), but pointless.

The unit is bound to `graphical-session.target`, so it starts only in sessions that activate that target (uwsm does, and so do Plasma and GNOME). It restarts the wallpaper on failure, runs at `Nice=10` and logs to the journal:

```bash
journalctl --user -u animated-space-background -f
```

If that reports "No journal files were found", see [troubleshooting §2](troubleshooting.md#2-where-the-logs-are).

## 11. Tuning

`~/.config/animated-space-background/config.toml` (all optional; full reference in [configuration.md](configuration.md)):

```toml
fps = 2.0            # updates per second on mains power
battery_fps = 1.0    # on battery
font_scale = 1.0     # >1 = bigger glyphs, coarser grid

[scene]
orbit_minutes = 92.0 # ISS-like; larger = slower
milky_way = 1.0      # 0 disables
twinkle = 1.0        # 0 disables
```

Apply with `pkill -HUP -f '^([^ ]*/)?animated-space-background run'` or the Super+Alt+W binding above. To measure the cost on your machine:

```bash
animated-space-background bench --size 3840x2160
```

## 12. Troubleshooting

| Symptom | Check / fix |
|---|---|
| Old wallpaper still shows | `pgrep -a 'hyprpaper\|swww\|swaybg\|mpvpaper'`, kill it and remove it from autostart (section 3, step 2). |
| Plain dark background, no Earth | Is it running? `pgrep -af animated-space-background`. Start it by hand to see its log: `animated-space-background run`. |
| `already running for this Wayland display` | A copy is running: `pkill -f '^([^ ]*/)?animated-space-background (run|screensaver)'`, then start again. |
| Nothing after login, works by hand | The `pcall(require, "animated-space-background")` line is missing, or `animated-space-background.lua` lacks the `hyprland.start` block. Check `ls ~/.config/hypr/animated-space-background.lua`. |
| Config change in `hyprland.lua` has no effect | A Lua error stops the rest of that file. Hyprland shows an error notification on reload; fix the reported line. `pcall(require, …)` isolates errors inside `animated-space-background.lua`. |
| Is the layer there? | `hyprctl layers` lists the `animated-space-background` namespace per monitor (level 0 = background). |
| hyprlock shows a black/flat background | Run `animated-space-background check --hyprlock`; it names the cause and the fix. The usual causes: (1) the file comes from an older animated-space-background that wrote one block per monitor name, so after docking, undocking or changing docks the current monitor has no block: run `animated-space-background hyprlock-config --write` once, and the new file covers every monitor; (2) the file is the stub from `animated-space-background disable`: run `animated-space-background enable`; (3) the `source =` line is missing, or points at another `HOME` (for example after `sudo animated-space-background enable`); (4) hyprlock older than 0.7. |
| hyprlock refuses to start after uninstalling | Shouldn't happen: `disable` leaves a valid stub. If you deleted files by hand, remove the `source = …animated-space-background-hyprlock.conf` line. |
| CPU higher than expected | `animated-space-background bench`; lower `fps` / `battery_fps`. A fullscreen window should stop work entirely; if CPU stays up then, report your Hyprland version. |
| Fonts missing | `animated-space-background check`; install DejaVu fonts (`dejavu-sans-mono-fonts`, `fonts-dejavu-mono`, `media-fonts/dejavu`). |

Logs: animated-space-background writes to stderr. Started by `hl.exec_cmd`, its output goes wherever Hyprland's own stderr goes, which is often nowhere you can read. To see it, restart it in a terminal: `pkill -f '^([^ ]*/)?animated-space-background (run|screensaver)'; animated-space-background run`. Started by systemd, use `journalctl --user -u animated-space-background`. Lock-screen frame errors are in `$XDG_RUNTIME_DIR/animated-space-background/frame.log`. More in [troubleshooting](troubleshooting.md#2-where-the-logs-are).

## 13. Legacy Hyprland (< 0.55, hyprland.conf)

```bash
animated-space-background enable --hypr-conf
```

This writes `~/.config/hypr/animated-space-background.conf` (hyprlang):

```ini
exec-once = animated-space-background run
layerrule = noanim, ^animated-space-background$
layerrule = noanim, ^animated-space-background-screensaver$

misc {
    disable_hyprland_logo = true
    force_default_wallpaper = 0
    background_color = rgb(0F0E14)
}
```

To finish:

- In `hyprland.conf`, add `source = ~/.config/hypr/animated-space-background.conf` and remove `exec-once = hyprpaper` (or swww/swaybg).
- In hypridle, use the old dispatcher syntax: `hyprctl dispatch dpms off` / `on`.
- hyprlock and the rest of this guide are the same.

When you upgrade Hyprland to 0.55+, run `animated-space-background enable` again; it detects `hyprland.lua` and writes the Lua snippet.

## 14. Roll back / uninstall

```bash
animated-space-background disable
```

This stops the wallpaper and replaces the files animated-space-background wrote with **harmless stubs**: an empty Lua module, and a plain crust-coloured hyprlock background. Leftover `require` / `source` lines therefore never break Hyprland or hyprlock. Then:

1. Remove `pcall(require, "animated-space-background")` from `hyprland.lua` and the `source = …animated-space-background-hyprlock.conf` line from `hyprlock.conf`.
2. Delete the stub files `~/.config/hypr/animated-space-background.lua`, `~/.config/hypr/animated-space-background-hyprlock.conf`, and the screensaver listener in `hypridle.conf` if you added it.
3. Restore your old wallpaper line, e.g. `hl.exec_cmd("hyprpaper")`, and your old hyprlock `background` block.
4. Remove the package (see [install.md](install.md)). `~/.config/animated-space-background/` and `~/.local/share/animated-space-background/` hold only your settings and rendered lock frames; delete them if you like.
