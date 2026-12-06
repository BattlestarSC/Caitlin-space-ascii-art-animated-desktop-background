#!/usr/bin/env bash
# End-to-end test of the hyprlock integration under a headless sway session:
# generate the blocks, then `animated-space-background check --hyprlock` must pass on a
# correct setup and must name each known way to end up with a black lock.
# hyprlock itself is not needed (it cannot render without a GPU here); if it
# is installed, its version is checked too. Needs sway; used by CI.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
bin=${ANIMATED_SPACE_BACKGROUND:-$root/target/release/animated-space-background}
work=$(mktemp -d)
export HOME="$work/home" XDG_CONFIG_HOME= XDG_DATA_HOME= XDG_RUNTIME_DIR="$work/xdg"
mkdir -p "$HOME/.config/hypr"
mkdir -m 0700 -p "$XDG_RUNTIME_DIR"
WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman sway -c /dev/null >"$work/sway.log" 2>&1 &
sway_pid=$!
trap 'kill $sway_pid 2>/dev/null; rm -rf "$work"' EXIT
for _ in $(seq 50); do
    WAYLAND_DISPLAY=$(ls "$XDG_RUNTIME_DIR" | grep -E '^wayland-[0-9]+$' | head -1 || true)
    [ -n "$WAYLAND_DISPLAY" ] && break
    sleep 0.2
done
export WAYLAND_DISPLAY SWAYSOCK=$(ls "$XDG_RUNTIME_DIR"/sway-ipc.* 2>/dev/null | head -1)
hypr="$HOME/.config/hypr"
gen="$hypr/animated-space-background-hyprlock.conf"
fails=0

expect() { # expect pass|fail <grep pattern> <description>
    local want=$1 pattern=$2 what=$3 out rc=0
    out=$("$bin" check --hyprlock 2>&1) || rc=$?
    if { [ "$want" = pass ] && [ $rc -ne 0 ]; } || { [ "$want" = fail ] && [ $rc -eq 0 ]; } \
        || ! grep -qE -- "$pattern" <<<"$out"; then
        echo "FAILED: $what (exit $rc, wanted $want, pattern '$pattern')"; echo "$out" | sed 's/^/    /'
        fails=$((fails + 1))
    else
        echo "ok: $what"
    fi
}

"$bin" hyprlock-config --write >/dev/null
printf 'source = ~/.config/hypr/animated-space-background-hyprlock.conf\nlabel {\n    monitor =\n    text = $TIME\n}\n' >"$hypr/hyprlock.conf"
good=$(cat "$gen")

n_blocks=$(grep -c '^background {' "$gen"); n_named=$(grep -cE '^\s*monitor = .+' "$gen" || true)
if [ "$n_blocks" = 1 ] && [ "$n_named" = 0 ] && grep -q 'reload_cmd = .* frame --size auto$' "$gen"; then
    echo "ok: one block for every monitor, no display names, frame --size auto"
else
    echo "FAILED: generated file is not display-agnostic"; sed 's/^/    /' "$gen"; fails=$((fails + 1))
fi
expect pass 'all checks passed|first warning: hyprlock is not in PATH' "generated setup passes"
expect pass 'background on every monitor' "covers every monitor"
expect pass 'reload_cmd output \([0-9]+ ms\)' "reload_cmd prints a loadable frame"

printf 'label {\n    text = x\n}\n' >"$hypr/hyprlock.conf"
expect fail 'no top-level `source =`' "missing source line"
printf 'source = ~/.config/hypr/animated-space-background-hyprlock.conf\nbackground {\n    monitor =\n    path = /nonexistent.png\n}\n' >"$hypr/hyprlock.conf"
expect fail 'own `background` block' "competing background block"
printf 'source = ~/.config/hypr/animated-space-background-hyprlock.conf\n' >"$hypr/hyprlock.conf"

# The reported case: an old per-monitor file generated while docked
# (DVI-I-1), now on another display -> black; check must say so.
printf 'background {\n    monitor = DVI-I-1\n    path = %s\n    reload_cmd = %s frame --size 3840x2160\n}\n' \
    "$HOME/.local/share/animated-space-background/lock.png" "$bin" >"$gen"
expect fail 'HEADLESS-1: no `background` block matches' "old file tied to an absent monitor"
printf '%s\n' "$good" >"$gen"

# A second, larger monitor appears (dock): no regeneration; auto size follows it.
swaymsg create_output >/dev/null
sleep 0.5
second=$(swaymsg -t get_outputs | python3 -c 'import json,sys; print([o["name"] for o in json.load(sys.stdin) if o["name"]!="HEADLESS-1"][0])')
swaymsg output "$second" resolution 2560x1440 >/dev/null
sleep 0.5
p=$("$bin" frame --size auto)
size=$(python3 -c 'import sys,struct; d=open(sys.argv[1],"rb").read(24); print("%dx%d" % struct.unpack(">II", d[16:24]))' "$p")
if [ "$size" = 2560x1440 ]; then echo "ok: frame --size auto follows the largest monitor ($second $size)"; else
    echo "FAILED: frame --size auto gave $size, want 2560x1440"; fails=$((fails + 1)); fi
# Two calls inside one 0.5 s tick must share a frame; retry in case a pair
# straddles a tick boundary.
cached=no
for _ in 1 2 3; do
    a=$("$bin" frame --size auto); b=$("$bin" frame --size auto)
    [ "$a" = "$b" ] && { cached=yes; break; }
done
if [ $cached = yes ]; then echo "ok: second call in the same tick reuses the frame"; else
    echo "FAILED: per-tick cache ($a vs $b)"; fails=$((fails + 1)); fi
expect pass 'background on every monitor' "two monitors, same file, no regeneration"
expect pass "$second 2560x1440: pixel-exact" "aspect note names the pixel-exact monitor"
swaymsg output "$second" unplug >/dev/null 2>&1 || true
sleep 0.5
expect pass 'background on every monitor' "monitor unplugged, same file"

sed 's|lock\.png|missing.png|' <<<"$good" >"$gen"
expect fail 'cannot be loaded' "missing first frame"

printf '# animated-space-background disabled: plain Quasar crust lock background.\nbackground {\n    monitor =\n    path =\n    color = rgb(0F0E14)\n}\n' >"$gen"
expect fail 'stub left by `animated-space-background disable`' "disable stub"

# frame: a failing render inside reload_cmd keeps the last good frame.
printf '%s\n' "$good" >"$gen"
"$bin" frame --size 1280x720 >/dev/null
mkdir -p "$HOME/.config/animated-space-background"
# A short [lock] interval, then wait past it, so the reload gate renders.
printf 'font = "/nonexistent.ttf"\n[lock]\nadaptive = false\nslow_interval = 1\n' >"$HOME/.config/animated-space-background/config.toml"
sleep 1.2
out=$("$bin" frame --size 1280x720 2>/dev/null) || true
if [ -f "$out" ] && grep -q 'nonexistent' "$XDG_RUNTIME_DIR/animated-space-background/frame.log"; then
    echo "ok: failing frame prints the last good frame and logs the error"
else
    echo "FAILED: frame fallback (stdout '$out')"; fails=$((fails + 1))
fi
expect pass 'frame.log has errors' "check reports frame.log"
rm "$HOME/.config/animated-space-background/config.toml"

# [lock] policy: hyprlock asks every second (reload_time = 1); `frame`
# renders only when the interval is due. load_factor 8 = always "idle" here
# (no battery in CI = mains) -> 1 FPS; load_factor 0.01 = always "busy" ->
# the 10 s slow interval.
"$bin" hyprlock-config --write >/dev/null
if grep -q 'reload_time = 1$' "$gen"; then echo "ok: adaptive lock asks hyprlock for a reload every second"; else
    echo "FAILED: reload_time is not 1"; grep reload_time "$gen"; fails=$((fails + 1)); fi
printf '[lock]\nload_factor = 8.0\n' >"$HOME/.config/animated-space-background/config.toml"
a=$("$bin" frame --size auto); sleep 1.2; b=$("$bin" frame --size auto)
if [ "$a" != "$b" ]; then echo "ok: idle on mains: a new frame each second"; else
    echo "FAILED: fast lock refresh did not render ($a)"; fails=$((fails + 1)); fi
printf '[lock]\nload_factor = 0.01\n' >"$HOME/.config/animated-space-background/config.toml"
"$bin" frame --size auto >/dev/null; sleep 1.5
a=$("$bin" frame --size auto); sleep 1.2; b=$("$bin" frame --size auto)
if [ "$a" = "$b" ]; then echo "ok: busy: keeps the frame until the slow interval"; else
    echo "FAILED: busy lock still rendered every second ($a vs $b)"; fails=$((fails + 1)); fi
expect pass 'lock refresh now: a new frame every 10 s \(load' "check reports the lock refresh decision"
printf '[lock]\nadaptive = false\n' >"$HOME/.config/animated-space-background/config.toml"
expect pass 'reload_time = 1 but the \[lock\] settings need 10' "check flags a stale reload_time"
"$bin" hyprlock-config --write >/dev/null
grep -q 'reload_time = 10$' "$gen" && echo "ok: adaptive off: reload_time = slow_interval" || { echo "FAILED: adaptive off"; fails=$((fails + 1)); }
rm "$HOME/.config/animated-space-background/config.toml"

if command -v hyprlock >/dev/null; then
    expect pass "OK   hyprlock [0-9]" "hyprlock version accepted"
fi

[ $fails -eq 0 ] && echo "all hyprlock checks behaved as expected"
exit $fails
