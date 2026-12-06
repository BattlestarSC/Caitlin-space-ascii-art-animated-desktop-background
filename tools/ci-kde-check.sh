#!/usr/bin/env bash
# KDE `enable` / `disable` end to end, without Plasma: stub dbus-send,
# plasmashell and sudo record what animated-space-background asks of the session, and a
# throwaway HOME holds kscreenlockerrc / powerdevilrc (Plasma 6) and
# powermanagementprofilesrc (Plasma 5).
#
#   tools/ci-kde-check.sh [path/to/animated-space-background] [--system]
#
# The user part must run as a normal user (enable/disable refuse root); as
# root it drops to `nobody` with setpriv. --system also runs the root-side
# login-screen helper (`greeter`) against fake SDDM and Plasma Login
# Manager setups. That writes to the real /etc, /usr/share/sddm and
# /var/lib/animated-space-background (and removes them again), so only use it in a
# throwaway VM or container, as CI does.
set -euo pipefail

bin=$(readlink -f "${1:-target/release/animated-space-background}")
system=0
[[ ${2:-} == --system ]] && system=1
work=$(mktemp -d /var/tmp/qe-kde.XXXXXX)
trap 'pkill -f "$work/animated-space-background run" 2>/dev/null || true; rm -rf "$work"' EXIT
fail() { echo "::error::$*"; exit 1; }
pass() { echo "ok: $*"; }

mkdir -p "$work/bin" "$work/h/.config" "$work/run"
cp "$bin" "$work/animated-space-background"
cat >"$work/bin/dbus-send" <<'EOF'
#!/bin/sh
# Answers like plasmashell / kscreenlocker / PowerDevil would.
echo "$*" >>"$SMOKE/dbus.log"
case "$*" in
  *evaluateScript*"o.push"*)
    printf 'method return time=1 sender=:1.5 -> destination=:1.9 serial=7 reply_serial=2\n   string "%s\n"\n' "$(cat "$SMOKE/desktops")" ;;
  *evaluateScript*"var m ="*)
    echo "$*" >"$SMOKE/restore.js"
    printf 'method return\n   string "2\n"\n'
    printf '1,org.kde.potd;2,org.kde.image' >"$SMOKE/desktops" ;;
  *evaluateScript*)
    printf '1,com.github.battlestarsc.animatedspacebackground;2,com.github.battlestarsc.animatedspacebackground' >"$SMOKE/desktops"
    printf 'method return\n   string ""\n' ;;
  *) printf 'method return\n' ;;
esac
EOF
printf '#!/bin/sh\necho "plasmashell $(cat "$SMOKE/plasma-version")"\n' >"$work/bin/plasmashell"
printf '#!/bin/sh\necho "plasma-apply-wallpaperimage $*" >>"$SMOKE/dbus.log"\n' >"$work/bin/plasma-apply-wallpaperimage"
echo 6.6.2 >"$work/plasma-version"
printf '#!/bin/sh\necho "sudo $*" >>"$SMOKE/dbus.log"\n' >"$work/bin/sudo"
chmod +x "$work/bin/"*
printf '1,org.kde.potd;2,org.kde.image' >"$work/desktops"
lockrc="$work/h/.config/kscreenlockerrc"
printf '[Daemon]\nAutolock=true\nTimeout=5\n\n[Greeter]\nTheme=org.kde.breeze.desktop\n' >"$lockrc"
backup="$work/h/.local/share/animated-space-background/kde-backup"

as_user=()
if [[ $(id -u) == 0 ]]; then
    chown -R 65534:65534 "$work"
    chmod 755 "$work"
    as_user=(setpriv --reuid 65534 --regid 65534 --clear-groups)
fi
chmod 700 "$work/run"
qe() {
    "${as_user[@]}" env -i PATH="$work/bin:/usr/bin:/bin" HOME="${QH:-$work/h}" XDG_RUNTIME_DIR="$work/run" \
        XDG_CURRENT_DESKTOP=KDE SMOKE="$work" "$work/animated-space-background" "$@" </dev/null
}
get() { grep -m1 "^$2=" "$1" | cut -d= -f2-; }

# 1. disable before enable: refuses, changes nothing, explains.
cp "$lockrc" "$work/lock.orig"
if qe disable >"$work/out" 2>&1; then fail "disable without a manifest succeeded"; fi
grep -q "no record of \`animated-space-background enable\`" "$work/out" || fail "no-manifest message missing"
grep -q "Wallpaper type: Image" "$work/out" || fail "manual steps missing"
cmp -s "$lockrc" "$work/lock.orig" || fail "disable without a manifest changed kscreenlockerrc"
pass "disable without a record refuses and prints manual steps"

# 2. enable: desktops, lock screen, idle chain; greeter skipped (no DM here).
qe enable --mode classic >"$work/out" 2>&1 || { cat "$work/out"; fail "enable failed"; }
cat "$work/out"
[[ -f $backup/kscreenlockerrc.before-enable && -f $backup/manifest ]] || fail "backup or manifest missing"
cmp -s "$backup/kscreenlockerrc.before-enable" "$work/lock.orig" || fail "backup differs from the original"
[[ $(get "$lockrc" Timeout) == 15 ]] || fail "lock timeout not 15"
[[ $(get "$lockrc" WallpaperPlugin) == com.github.battlestarsc.animatedspacebackground ]] || fail "lock wallpaper not set"
[[ $(get "$lockrc" hideClockWhenIdle) == true ]] || fail "hideClockWhenIdle not set (Plasma 6.6)"
power="$work/h/.config/powerdevilrc"
[[ $(get "$power" TurnOffDisplayIdleTimeoutSec) == 4200 ]] || fail "display-off not 70 min"
[[ $(get "$power" TurnOffDisplayIdleTimeoutWhenLockedSec) == 3300 ]] || fail "display-off when locked not 55 min"
[[ $(get "$power" AutoSuspendIdleTimeoutSec) == 6000 ]] || fail "suspend not moved past the chain"
grep -q "org.kde.screensaver.configure" "$work/dbus.log" || fail "screen locker not reloaded"
grep -q "refreshStatus" "$work/dbus.log" || fail "PowerDevil not reloaded"
grep -qP '^desktop\t1\torg.kde.potd$' "$backup/manifest" || fail "desktop 1 not recorded"
grep -q "login screen: skipped" "$work/out" || fail "greeter skip note missing"
pass "enable sets desktop, lock screen and idle chain, with backup and manifest first"

# 3. enable again with other timeouts keeps the original "before" values.
qe enable --lock-screen --lock-after 5 --off-after 20 >"$work/out" 2>&1 || { cat "$work/out"; fail "re-enable failed"; }
[[ $(get "$power" TurnOffDisplayIdleTimeoutSec) == 2100 ]] || fail "re-enable did not update display-off"
grep -qP '^key\tlock\tkscreenlockerrc\t\[Daemon\]\tTimeout\t=5\t=5$' "$backup/manifest" || fail "original Timeout lost"
pass "re-enable updates settings and keeps the original values"

# 4. The user changes a setting after enable and adds an unrelated key.
"${as_user[@]}" sed -i 's/^Timeout=5$/Timeout=30/; s/^Autolock=true$/Autolock=true\nLockGrace=10/' "$lockrc"

# 5. disable: 3-way restore.
qe disable >"$work/out" 2>&1 || { cat "$work/out"; fail "disable failed"; }
cat "$work/out"
[[ $(get "$lockrc" Timeout) == 30 ]] || fail "user's Timeout not kept"
grep -q "Timeout: kept 30" "$work/out" || fail "kept value not reported"
[[ $(get "$lockrc" LockGrace) == 10 ]] || fail "unrelated key lost"
grep -q WallpaperPlugin "$lockrc" && fail "lock wallpaper not removed"
grep -q hideClockWhenIdle "$lockrc" && fail "hideClockWhenIdle not removed"
grep -q '^\[Greeter\]\[LnF\]' "$lockrc" && fail "empty group left behind"
[[ -e $power ]] && fail "powerdevilrc created by enable not removed"
grep -q '"1": "org.kde.potd"' "$work/restore.js" || fail "desktop restore script wrong"
ls -d "$work/h/.local/share/animated-space-background/kde-backup.restored-"* >/dev/null || fail "backup dir not renamed"
pass "disable restores, keeps the user's change and unrelated keys, removes created files"

# 6. Only KDE and GNOME take the idle-chain flags.
if "${as_user[@]}" env -i PATH=/usr/bin:/bin HOME="$work/h" XDG_CURRENT_DESKTOP=Hyprland \
    "$work/animated-space-background" enable --lock-after 5 </dev/null >/dev/null 2>&1; then
    fail "--lock-after accepted on Hyprland"
fi
pass "idle-chain options refused elsewhere"

# 7. Plasma 5 (Kubuntu 24.04): a refreshed still on the desktops and the lock
# screen, the idle chain in PowerDevil 5's powermanagementprofilesrc.
echo 5.27.11 >"$work/plasma-version"
export QH=$work/h5
"${as_user[@]}" mkdir -p "$QH/.config"
lock5="$QH/.config/kscreenlockerrc"
pm5="$QH/.config/powermanagementprofilesrc"
printf '[Daemon]\nTimeout=5\n' | "${as_user[@]}" tee "$lock5" >/dev/null
# Plasma 5.27's AC defaults, as PowerDevil writes them at first login.
printf '[AC]\nicon=battery-charging\n\n[AC][DPMSControl]\nidleTime=600\nlockBeforeTurnOff=0\n\n[AC][DimDisplay]\nidleTime=300000\n\n[AC][SuspendSession]\nidleTime=900000\nsuspendThenHibernate=false\nsuspendType=1\n\n[Battery][DPMSControl]\nidleTime=300\n' |
    "${as_user[@]}" tee "$pm5" >/dev/null
cp "$lock5" "$work/lock5.orig"
cp "$pm5" "$work/pm5.orig"
printf '1,org.kde.potd,;2,org.kde.image,%%2Fusr%%2Fshare%%2Fwallpapers%%2FNext%%2Fcontents%%2Fimages%%2F1920x1080.png' >"$work/desktops"
: >"$work/dbus.log"
qe enable --mode classic >"$work/out" 2>&1 || { cat "$work/out"; fail "enable (Plasma 5) failed"; }
cat "$work/out"
pkill -f "$work/animated-space-background run" 2>/dev/null || true
[[ $(get "$lock5" WallpaperPlugin) == org.kde.image ]] || fail "Plasma 5 lock wallpaper plugin not Image"
[[ $(get "$lock5" Image) == "file://$QH/.local/share/animated-space-background/lockscreen.png" ]] || fail "Plasma 5 lock image wrong"
[[ $(get "$lock5" alwaysShowClock) == false ]] || fail "Plasma 5 clock not hidden"
[[ $(get "$lock5" Timeout) == 15 ]] || fail "Plasma 5 lock timeout not 15"
sect() { awk -v g="$2" '$0 == g { on = 1; next } /^\[/ { on = 0 } on && /^idleTime=/ { sub(/^idleTime=/, ""); print }' "$1"; }
[[ $(sect "$pm5" '[AC][DPMSControl]') == 4200 ]] || fail "Plasma 5 display-off not 70 min (s)"
[[ $(sect "$pm5" '[AC][DimDisplay]') == 4140000 ]] || fail "Plasma 5 dim not a minute earlier (ms)"
[[ $(sect "$pm5" '[AC][SuspendSession]') == 6000000 ]] || fail "Plasma 5 suspend not moved past the chain (ms)"
[[ $(sect "$pm5" '[Battery][DPMSControl]') == 300 ]] || fail "Plasma 5 battery profile changed"
grep -q "refreshStatus" "$work/dbus.log" || fail "PowerDevil not reloaded"
backup5="$QH/.local/share/animated-space-background/kde-backup"
cmp -s "$backup5/powermanagementprofilesrc.before-enable" "$work/pm5.orig" || fail "Plasma 5 backup differs"
grep -qP '^desktop-image\t2\t=/usr/share/wallpapers/Next/contents/images/1920x1080.png$' "$backup5/manifest" ||
    fail "Plasma 5 desktop image not recorded"
[[ -f $QH/.config/animated-space-background/enabled ]] || fail "Plasma 5 opt-in marker missing"
grep -q "evaluateScript.*wallpaperPlugin = " "$work/dbus.log" && fail "Plasma 5 enable switched plugins by script"
pass "Plasma 5: still on desktops and lock screen, chain in powermanagementprofilesrc, backups first"

printf '1,org.kde.image,;2,org.kde.image,' >"$work/desktops"
qe disable >"$work/out" 2>&1 || { cat "$work/out"; fail "disable (Plasma 5) failed"; }
cat "$work/out"
cmp -s "$pm5" "$work/pm5.orig" || { diff "$work/pm5.orig" "$pm5"; fail "powermanagementprofilesrc not restored"; }
cmp -s "$lock5" "$work/lock5.orig" || { diff "$work/lock5.orig" "$lock5"; fail "Plasma 5 kscreenlockerrc not restored"; }
grep -q '"1": \["org.kde.potd", null\]' "$work/restore.js" || fail "Plasma 5 restore script: desktop 1 wrong"
grep -q '"2": \["org.kde.image", "/usr/share/wallpapers/Next/contents/images/1920x1080.png"\]' "$work/restore.js" ||
    fail "Plasma 5 restore script: desktop 2 wrong"
[[ -e $QH/.config/animated-space-background/enabled ]] && fail "Plasma 5 opt-in marker left behind"
ls -d "$QH/.local/share/animated-space-background/kde-backup.restored-"* >/dev/null || fail "Plasma 5 backup dir not renamed"
pass "Plasma 5: disable restores PowerDevil, the lock screen and each desktop's own image"

# 8. Plasma 5 set up by 0.2.6 (no record): disable stops it as 0.2.6 did.
export QH=$work/h5b
"${as_user[@]}" mkdir -p "$QH/.config/animated-space-background"
"${as_user[@]}" touch "$QH/.config/animated-space-background/enabled"
qe disable >"$work/out" 2>&1 || { cat "$work/out"; fail "unrecorded disable (Plasma 5) failed"; }
grep -q "no record of \`enable\`" "$work/out" || fail "Plasma 5 unrecorded note missing"
[[ -e $QH/.config/animated-space-background/enabled ]] && fail "Plasma 5 unrecorded disable kept the opt-in"
unset QH
echo 6.6.2 >"$work/plasma-version"
pass "Plasma 5 without a record: disable stops the wallpaper like 0.2.6"

[[ $system == 1 ]] || { echo "user-side KDE checks passed (run with --system for the login screen)"; exit 0; }

# 9. Root side: the login-screen helper.
root=()
[[ $(id -u) == 0 ]] || root=(sudo -n)
dm=/etc/systemd/system/display-manager.service
for f in "$dm" /etc/plasmalogin.conf /etc/plasmalogin.conf.d /etc/sddm.conf.d /usr/share/sddm /var/lib/animated-space-background; do
    [[ -e $f ]] && fail "$f exists; --system needs a machine without a display manager"
done
cleanup_system() {
    "${root[@]}" rm -rf "$dm" /etc/plasmalogin.conf /etc/plasmalogin.conf.d /etc/sddm.conf.d /usr/share/sddm /var/lib/animated-space-background
}
trap 'cleanup_system; rm -rf "$work"' EXIT
greeter() { "${root[@]}" env -i PATH=/usr/bin:/bin HOME=/root "$work/animated-space-background" greeter "$@"; }

"${root[@]}" mkdir -p /etc/systemd/system
"${root[@]}" ln -s /usr/lib/systemd/system/plasmalogin.service "$dm"
printf '[Greeter]\nWallpaperPluginId=org.kde.potd\n' | "${root[@]}" tee /etc/plasmalogin.conf >/dev/null
greeter enable --size 1280x720 --mode classic | tee "$work/out"
file /var/lib/animated-space-background/greeter.png | grep -q "PNG image data, 1280 x 720" || fail "greeter image not rendered"
grep -q '^Image=file:///var/lib/animated-space-background/greeter.png$' /etc/plasmalogin.conf.d/90-animated-space-background.conf || fail "drop-in wrong"
grep -q "WallpaperPluginId=org.kde.potd" "$work/out" || fail "override warning missing"
greeter disable
[[ -e /etc/plasmalogin.conf.d/90-animated-space-background.conf ]] && fail "drop-in not removed"
pass "Plasma Login Manager: drop-in written, override reported, removed again"

cleanup_system
"${root[@]}" mkdir -p /etc/systemd/system /etc/sddm.conf.d /usr/share/sddm/themes/breeze
"${root[@]}" ln -s /usr/lib/systemd/system/sddm.service "$dm"
printf '[Theme]\nCurrent=breeze\n' | "${root[@]}" tee /etc/sddm.conf.d/kde_settings.conf >/dev/null
printf '[General]\nbackground=x.png\ntype=image\n' | "${root[@]}" tee /usr/share/sddm/themes/breeze/theme.conf >/dev/null
tcu=/usr/share/sddm/themes/breeze/theme.conf.user
printf '[General]\nshowClock=true\ntype=color\n' | "${root[@]}" tee "$tcu" >/dev/null
cp "$tcu" "$work/tcu.orig"
greeter enable --size 1280x720 --mode real
grep -q '^background=/var/lib/animated-space-background/greeter.png$' "$tcu" || fail "SDDM background not set"
"${root[@]}" sed -i 's/^type=image$/type=color/' "$tcu"
greeter disable | tee "$work/out"
grep -q "type: kept color" "$work/out" || fail "SDDM user change not kept"
cmp -s "$tcu" "$work/tcu.orig" || fail "SDDM theme.conf.user not restored"
pass "SDDM: theme.conf.user set and restored with the user's change kept"

# `kde-greeter`, the 0.2.6 name, still works (and still needs root).
if [[ $(id -u) != 0 ]] && "$work/animated-space-background" kde-greeter enable >/dev/null 2>&1; then
    fail "kde-greeter ran without root"
fi
"${root[@]}" env -i PATH=/usr/bin:/bin "$work/animated-space-background" kde-greeter disable >"$work/out" 2>&1 || true
grep -qi "unknown\|usage" "$work/out" && fail "kde-greeter alias gone"
echo "all KDE checks passed"
