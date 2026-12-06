# Testing animated-space-background

## Automated (CI and `cargo test`)

- **Parity.** `animated-space-background render --static` reproduces `quasar-ascii-earth/rendered/quasar-earth-moon.json` cell for cell. With the same FreeType hinting, the PNG is pixel-identical to `generate.py`.
- **Layouts.** 16 resolutions from 1280×720 to 15360×8640 (including ultrawide and portrait) render. The Moon never touches the lock-screen controls column over a full period.
- **Determinism and damage.** The scene at a given time is deterministic. Partial repaint is byte-identical to full repaint. The median per-tick damage stays under 5 %.
- **Unit checks.** Config validation, battery detection, the PQ encoder, the CPython RNG port and SHA-256.
- **Real mode.**
  - The sun and Moon are tested against 2026 events: equinox, both solstices, the equation of time, two solar eclipses (new Moon) and a lunar eclipse (full Moon).
  - The infrared-to-cloud conversion is tested: cold cloud counts, cold polar ground does not, and gaps and the poles are invalid.
  - Scene tests: the real sun matches the subsolar point, city lights appear on the night side, a cloud map changes the picture, and classic mode is unaffected.
  - CI also runs `fetch-clouds` on an offline fixture, then `check` and a real-mode render.
  - Static parity proves the classic default is unchanged.
- **Lock refresh policy.** Unit tests cover the power, load and config decision. The hyprlock harness checks that an idle machine on mains renders a new frame each second, that a busy one keeps its frame until the slow interval, that `check` reports the decision, and that it flags a stale `reload_time`.
- **hyprlock setup.** `tools/ci-hyprlock-check.sh` runs under headless sway. It generates the blocks and checks that `animated-space-background check --hyprlock` passes on a correct setup. It also checks that the command names each known cause of a black lock: missing `source`, a competing `background` block, an old per-monitor file on another monitor, a missing first frame, and the `disable` stub. It also checks that the single generated block covers a second monitor that is added and then unplugged, that `frame --size auto` follows the largest monitor and renders only once per tick, and that a failing `frame` keeps the last good image. hyprlock's own rendering is not covered, because it needs a GPU.

## Measure resource use on your machine

```bash
animated-space-background bench --size 3840x2160      # per-tick cost of one layout
```

With the daemon running:

```bash
pid=$(cat "$XDG_RUNTIME_DIR/animated-space-background/daemon.pid")
t0=$(awk '{print $14+$15}' /proc/$pid/stat); sleep 60; t1=$(awk '{print $14+$15}' /proc/$pid/stat)
echo "CPU: $(( (t1-t0) ))/$(getconf CLK_TCK) s per 60 s"
grep -E '^(Rss|Private_Dirty|Pss_Shmem)' /proc/$pid/smaps_rollup
```

Check the compositor's GPU load with the daemon running and stopped, using `intel_gpu_top`, `radeontop` or `nvidia-smi dmon`. On battery the tick rate drops to `battery_fps`.

## Manual checklist (not verifiable in CI)

Record the results per machine and desktop.

### Hyprland

- [ ] `animated-space-background enable`, add the `source` lines, re-login. The wallpaper shows on every monitor, including after hot-plugging one.
- [ ] Fractional scale (e.g. 1.5). `run` logs `buffer <native px> (viewport)` and the glyphs are crisp.
- [ ] Fullscreen window: CPU drops to ~0 (no frame callbacks for hidden layers). If it doesn't, report the Hyprland version.
- [ ] hyprlock: `animated-space-background check --hyprlock` passes and reports the lock refresh decision. The background changes every second on mains power when idle, and every 10 s on battery or under load. The controls sit at 70 % width, and unlocking still works.
- [ ] hyprlock with changing monitors: lock on the laptop panel alone, docked, and on a second dock. Every attached display shows the Earth, without re-running `hyprlock-config`.
- [ ] hypridle screensaver: appears after the timeout and dismisses on key, mouse or scroll.
- [ ] HDR monitor (`monitor = …, bitdepth, 10, cm, hdr`): `run` logs `HDR output, PQ/BT.2020 10-bit`. Stars and glint peak above white, and the palette otherwise looks the same as SDR.

### GNOME 47 / 48 / 49 / 50

- [ ] After install, log out and back in, then `animated-space-background enable`. The wallpaper shows on the desktop, in the overview and on the lock screen.
- [ ] Renderer windows do not appear in Alt+Tab, the overview, the dash or the app grid.
- [ ] Monitor hot-plug and scale changes. After a few seconds each monitor shows its own full scene.
- [ ] `journalctl --user -f /usr/bin/gnome-shell` shows no extension errors. Run `gnome-extensions info animated-space-background@battlestarsc.github.io`.
- [ ] HDR (GNOME 48+): HDR highlights are present when HDR is enabled in Settings → Displays.
- [ ] `enable` prints each setting as `old -> new`; Settings → Privacy & Security → Screen Lock shows "Blank screen delay" 15 min and automatic lock on; Settings → Power shows automatic suspend at 1 h 40 min (or the user's longer/never setting unchanged).
- [ ] Idle chain with short values (`enable --lock-screen --lock-after 1`): after 1 min the screen fades to black and locks; waking it shows the animated lock screen.
- [ ] `disable` after changing the blank delay in Settings: the delay is reported as kept; everything else is back as before `enable`. An extension enabled before `enable` stays enabled.
- [ ] Login screen (`enable --greeter`): asks for sudo; after a reboot GDM shows the Earth behind the login dialog (Ubuntu 26.04: Ubuntu's login-screen setting; Debian 13 / EL 10: the extension in GDM, check `journalctl -b _UID=$(id -u gdm)` for extension errors); `disable --greeter` and a reboot restore the stock login screen.
- [ ] After `disable --greeter`, no `95-animated-space-background` file remains under `/usr/share/gdm/dconf/` or `/etc/dconf/db/gdm.d/`.

### KDE Plasma 6

- [ ] `animated-space-background enable`. The desktop and lock screen (System Settings → Screen Locking) show the animation.
- [ ] Before the daemon publishes, the static artwork shows. After the daemon is killed, the last frame stays.
- [ ] After a fresh login (and right after `enable`), the desktop starts animating by itself within a few seconds of the daemon starting, without restarting plasmashell.
- [ ] Multiple monitors at different resolutions each get a native grid (`ls $XDG_RUNTIME_DIR/animated-space-background/grid`); identical monitors share one and show the same frame, also on the lock screen.
- [ ] Restart the daemon in-session (`pkill -f '^([^ ]*/)?animated-space-background (run|screensaver)'; animated-space-background run & disown`): the wallpaper keeps moving (grid numbers continue, they don't restart at 1).
- [ ] Change `font_scale` and `pkill -HUP -f '^([^ ]*/)?animated-space-background run'`: the wallpaper switches to the new glyph size without garbling.
- [ ] HDR on (System Settings → Display & Monitor): the wallpaper, lock screen and login screen look like the SDR version at Plasma's SDR brightness, with correct palette colours (no HDR highlights on Plasma).
- [ ] `enable` prints each change as `old -> new`; `~/.local/share/animated-space-background/kde-backup/` holds `*.before-enable` and `manifest`.
- [ ] Idle chain with short values (`enable --lock-screen --lock-after 1 --saver-after 1 --off-after 1`): locks after 1 min; the clock and password field fade 10 s after the last input, leaving only the Earth; the displays go off 2 min after the lock; nothing dims before that.
- [ ] Plasma 6.6+: the clock shows while the password field is visible (`hideClockWhenIdle`), not hidden for good.
- [ ] `disable` after changing the lock timeout in System Settings: the timeout is reported as kept; everything else is back as before `enable` (compare with the `.before-enable` copies).
- [ ] Desktop restore: an Image or Slideshow wallpaper chosen before `enable` returns with its picture/folder after `disable`.
- [ ] Login screen, Plasma Login Manager and SDDM: `enable --greeter` asks for sudo; after logging out the login screen shows the still; `disable --greeter` restores it.
- [ ] Without a terminal (`animated-space-background enable < /dev/null | cat`) the login screen is skipped and the sudo command printed.

### Older desktops (GNOME ≤ 46, Plasma 5)

- [ ] `animated-space-background enable` sets a rendered image as the wallpaper and refreshes it every `static_refresh` seconds.
- [ ] GNOME 46 (Ubuntu 24.04): the lock screen shows the blurred still; the idle chain is set as on 47+; `enable --greeter` puts the still on GDM (Ubuntu's login-screen setting) after a reboot.
- [ ] GNOME 40 (EL 9): `enable --greeter` is refused with a reason; the desktop and idle chain work.
- [ ] Plasma 5.27 (Kubuntu 24.04): the lock screen shows the still and the clock fades with the password field; System Settings → Power Management (AC) shows screen off at 70 min, dim at 69 min, suspend at 100 min (if suspend was on).
- [ ] Plasma 5: `disable` brings back each desktop's earlier wallpaper image and the Power Management values; SDDM shows the still after `enable --greeter` and the old background after `disable --greeter`.
- [ ] Plasma 5: no `powermanagementprofilesrc` yet (fresh account before the first login completes): `enable` says so and sets the rest.

### Real mode

- [ ] `animated-space-background enable` in a terminal asks classic or real; `animated-space-background mode real` / `mode classic` switch the desktop and lock screen without logging out, and turn the cloud timer on / off.
- [ ] Day/night matches reality: at local noon the area under the camera's ground track is lit; at night city lights appear.
- [ ] `systemctl --user enable --now animated-space-background-clouds.timer`. After about 2 minutes `animated-space-background check --mode real` says `real clouds from …`, and the cloud pattern matches a current satellite view.
- [ ] Offline (network down) for longer than `cloud_max_age`: clouds return to synthetic; nothing errors.
- [ ] SELinux enforcing with a confined user: `fetch-clouds` succeeds, or its denial is reported by `ausearch` (curl outgoing HTTPS).

### SELinux (EL 9/10)

Run each case with the wallpaper active for several minutes, including lock/unlock:

1. `targeted`, unconfined user.
2. `targeted`, confined `staff_u` and `user_u` users (`semanage login -a -s user_u <user>`).
3. `mls` policy (`SELINUXTYPE=mls`, relabel, reboot). Wayland desktops are rarely exercised under MLS; report desktop failures separately.

For each case, `getenforce` must report `Enforcing`. Then expose dontaudit rules and look for denials:

```bash
sudo semodule -DB
sudo ausearch -m AVC,USER_AVC -ts boot | grep -Ei 'animated-space|hyprlock|plasmashell|kscreenlocker|gnome-shell'
sudo semodule -B
```

The expected result is no denials attributable to animated-space-background, hyprlock running its `reload_cmd`, or plasmashell/kscreenlocker reading `$XDG_RUNTIME_DIR/animated-space-background`.

## Security notes

**Threat model.**

- animated-space-background is a single-user desktop program. It has no network code, no setuid parts, and no system D-Bus access.
- The one part that runs as root is the opt-in login-screen helper `greeter` (`kde-greeter` in 0.2.6), started through `sudo` by `enable`/`disable` at a terminal. It renders from built-in data with built-in settings and synthetic clouds, and reads nothing from any home directory. It writes only:
  - `/var/lib/animated-space-background/` (the image, mode 0644 in a 0755 directory, so the display manager's user can read it);
  - its own drop-in `/etc/plasmalogin.conf.d/90-animated-space-background.conf`, or its GDM keyfile `/usr/share/gdm/dconf/95-animated-space-background` / `/etc/dconf/db/gdm.d/95-animated-space-background` (each left alone if it lacks animated-space-background's marker), then runs GDM's own `generate-config` or `dconf update`;
  - or the current SDDM theme's `theme.conf.user`. The SDDM theme name from the config is refused if it contains `/` or starts with `.`.
- It runs with the user's own rights, and under the user's own SELinux domain.
- Its inputs are the user's own config file, the compositor (trusted), and files it writes itself under `$XDG_RUNTIME_DIR/animated-space-background` (mode 0700) and `~/.local/share/animated-space-background`.

**Review (November 2026).** No critical or high-severity issues were found. These items were fixed:

| Area | Fix |
|---|---|
| `disable` / pid files | A process is signalled only if `/proc/<pid>/exe` is the animated-space-background binary. Stale pid files, whose PID may have been reused by another process, are removed instead. |
| GNOME extension | Windows are hidden from Alt+Tab, the overview and app tracking only if `Meta.WaylandClient.owns_window()` confirmed them as the renderer's. A matching title alone is not enough. The packaged binary in `/usr/bin` is preferred over `PATH`. |
| File writes | Atomic writes use an unpredictable temp name created with `O_EXCL\|O_NOFOLLOW`. A symlink planted in a shared directory (e.g. `frame --out /tmp/…`) cannot redirect a write. |
| Generated configs | The binary path is shell-quoted in `exec-once` / hyprlock `reload_cmd`, and shell- then Lua-quoted in `animated-space-background.lua`. Paths containing line breaks are refused. |
| Compositor sizes | Output sizes are validated (at most 16384 per side unless scaled through `wp_viewporter`) before any buffer arithmetic. |

**Accepted (CI only).** GitHub Actions are referenced by tag, and Pillow 13.0.0 is installed from PyPI without hash pinning. The workflow token is read-only, the workflow has no secrets, and CI publishes nothing.

`unsafe` code is limited to two places:

- the cast of a page-aligned shared-memory mapping to `u32` pixels;
- reading the signal self-pipe registered with the event loop.
