#!/usr/bin/env bash
# GNOME `enable` / `disable` end to end, without GNOME Shell: a private D-Bus
# session with the real dconf service and GNOME's real schemas holds the
# settings; stubs answer only `gnome-shell --version` and `gnome-extensions`.
#
#   tools/ci-gnome-check.sh [path/to/animated-space-background] [--system]
#
# Needs dbus-run-session, dconf (dconf-cli, dconf-service) and the schemas
# from gsettings-desktop-schemas, gnome-settings-daemon-common and
# gnome-shell-common. The user part must run as a normal user (enable and
# disable refuse root); as root it drops to `nobody` with setpriv.
#
# --system also runs the root-side login-screen helper (`greeter`) against
# fake GDM setups: Ubuntu's (generate-config, com.ubuntu.login-screen) and
# EL's (/etc/dconf/db/gdm.d + dconf update), compiling the real dconf
# databases GDM would read. That writes to the real /etc, /usr/share and
# /var/lib (and removes it again), so only use it in a throwaway VM or
# container, as CI does.
set -euo pipefail

uuid=animated-space-background@battlestarsc.github.io
fail() { echo "::error::$*"; exit 1; }
pass() { echo "ok: $*"; }
get() { dconf read "/$1"; }

# ---------------------------------------------------------------------------
# User side: runs inside dbus-run-session as the unprivileged user.
user_checks() {
    local qe=("$WORK/animated-space-background")
    local ext=$HOME/.local/share/gnome-shell/extensions/$uuid
    local backup=$HOME/.local/share/animated-space-background/gnome-backup
    local s=org/gnome/desktop/session sv=org/gnome/desktop/screensaver
    local pw=org/gnome/settings-daemon/plugins/power bg=org/gnome/desktop/background

    mkdir -p "$ext"
    cp "$REPO/integrations/gnome-shell/$uuid/metadata.json" "$ext/"

    # --- GNOME 48: the extension, the idle chain ---------------------------
    echo 48 >"$WORK/version"

    # 1. disable before enable (0.2.6 kept no record): does what 0.2.6 did.
    "${qe[@]}" disable >"$WORK/out" 2>&1 || { cat "$WORK/out"; fail "unrecorded disable failed"; }
    grep -q "no record of \`enable\`" "$WORK/out" || fail "unrecorded disable: note missing"
    grep -q "gnome-extensions disable $uuid" "$WORK/calls" || fail "unrecorded disable: extension not disabled"
    [[ -z $(get $s/idle-delay) ]] || fail "unrecorded disable changed idle-delay"
    pass "disable without a record disables the extension, as 0.2.6 did, and changes no setting"

    # The user's own settings before enable.
    dconf write /$s/idle-delay 'uint32 600'
    dconf write /$pw/sleep-inactive-ac-timeout 1200

    # 2. enable: extension, idle chain, suspend after the chain; GDM untouched.
    "${qe[@]}" enable --mode classic >"$WORK/out" 2>&1 || { cat "$WORK/out"; fail "enable failed"; }
    cat "$WORK/out"
    [[ -f $backup/manifest ]] || fail "manifest missing"
    [[ $(get $s/idle-delay) == 'uint32 900' ]] || fail "idle-delay not 15 min: $(get $s/idle-delay)"
    [[ $(get $sv/lock-enabled) == true ]] || fail "lock not enabled"
    [[ $(get $sv/lock-delay) == 'uint32 0' ]] || fail "lock-delay not 0"
    [[ $(get $pw/sleep-inactive-ac-timeout) == 6000 ]] || fail "suspend not moved past the chain"
    [[ $(get org/gnome/shell/enabled-extensions) == *"'$uuid'"* ]] || fail "extension not enabled"
    grep -qP '^extension\t0$' "$backup/manifest" || fail "extension's earlier state not recorded"
    grep -qP "^key\tlock\tdconf\t\[org.gnome.desktop.session\]\tidle-delay\t=uint32 600\t=uint32 900$" \
        "$backup/manifest" || fail "idle-delay not recorded with its old value"
    grep -q "GDM is left unchanged by default" "$WORK/out" || fail "GDM note missing"
    grep -q sudo "$WORK/calls" && fail "enable without --greeter asked for sudo"
    pass "enable: extension, lock at 15 min, suspend after the chain, record first, GDM untouched"

    # 3. enable again with another time keeps the original "before" values.
    "${qe[@]}" enable --lock-screen --lock-after 5 >"$WORK/out" 2>&1 || { cat "$WORK/out"; fail "re-enable failed"; }
    [[ $(get $s/idle-delay) == 'uint32 300' ]] || fail "re-enable did not update idle-delay"
    grep -qP "\tidle-delay\t=uint32 600\t=uint32 300$" "$backup/manifest" || fail "original idle-delay lost"
    pass "re-enable updates the chain and keeps the original values"

    # 4. The user changes a setting after enable.
    dconf write /$sv/lock-delay 'uint32 30'

    # 5. disable: 3-way restore.
    "${qe[@]}" disable >"$WORK/out" 2>&1 || { cat "$WORK/out"; fail "disable failed"; }
    cat "$WORK/out"
    [[ $(get $s/idle-delay) == 'uint32 600' ]] || fail "idle-delay not restored"
    [[ -z $(get $sv/lock-enabled) ]] || fail "lock-enabled not reset to GNOME's default"
    [[ $(get $sv/lock-delay) == 'uint32 30' ]] || fail "user's lock-delay not kept"
    grep -q "lock-delay: kept uint32 30" "$WORK/out" || fail "kept value not reported"
    [[ $(get $pw/sleep-inactive-ac-timeout) == 1200 ]] || fail "suspend timeout not restored"
    [[ $(get org/gnome/shell/enabled-extensions) != *"'$uuid'"* ]] || fail "extension still enabled"
    ls -d "$HOME/.local/share/animated-space-background/gnome-backup.restored-"* >/dev/null || fail "record not moved aside"
    pass "disable restores, keeps the user's change, disables the extension"

    # 6. An extension enabled before `enable` stays enabled after `disable`.
    dconf write /org/gnome/shell/enabled-extensions "['$uuid']"
    "${qe[@]}" enable --desktop >"$WORK/out" 2>&1 || { cat "$WORK/out"; fail "enable --desktop failed"; }
    "${qe[@]}" disable >"$WORK/out" 2>&1 || { cat "$WORK/out"; fail "disable failed"; }
    grep -q "stays enabled" "$WORK/out" || fail "pre-enabled extension note missing"
    [[ $(get org/gnome/shell/enabled-extensions) == *"'$uuid'"* ]] || fail "pre-enabled extension was disabled"
    dconf reset /org/gnome/shell/enabled-extensions
    pass "an extension the user had enabled stays enabled"

    # 7. --lock-after 0: no lock; GNOME blanks after saver + off.
    "${qe[@]}" enable --lock-screen --lock-after 0 --saver-after 5 --off-after 10 >"$WORK/out" 2>&1 ||
        { cat "$WORK/out"; fail "enable --lock-after 0 failed"; }
    [[ $(get $sv/lock-enabled) == false ]] || fail "lock not turned off"
    [[ $(get $s/idle-delay) == 'uint32 900' ]] || fail "blank time not saver + off"
    "${qe[@]}" disable >/dev/null 2>&1 || fail "disable after --lock-after 0 failed"
    [[ -z $(get $sv/lock-enabled) && $(get $s/idle-delay) == 'uint32 600' ]] || fail "not restored"
    pass "--lock-after 0 turns the lock off and blanks after saver + off"

    # --- GNOME 46: a refreshed still ---------------------------------------
    echo 46 >"$WORK/version"

    # The lock part alone needs no wallpaper process: no opt-in, no daemon,
    # so nothing ever sets an unrecorded background.
    "${qe[@]}" enable --lock-screen >"$WORK/out" 2>&1 || { cat "$WORK/out"; fail "enable --lock-screen failed"; }
    [[ -e $HOME/.config/animated-space-background/enabled ]] && fail "--lock-screen alone opted in to the still refresh"
    grep -q "daemon:" "$WORK/out" && fail "--lock-screen alone started the wallpaper"
    [[ -z $(get $bg/picture-uri) ]] || fail "--lock-screen alone changed the background"
    "${qe[@]}" disable >/dev/null 2>&1 || fail "disable after --lock-screen failed"
    pass "GNOME 46: the lock part alone leaves the background and autostart alone"
    local mine="'file:///usr/share/backgrounds/mine.jpg'"
    dconf write /$bg/picture-uri "$mine"
    "${qe[@]}" enable --mode classic >"$WORK/out" 2>&1 || { cat "$WORK/out"; fail "enable (GNOME 46) failed"; }
    cat "$WORK/out"
    local still="'file://$HOME/.local/share/animated-space-background/wallpaper-a.png'"
    [[ $(get $bg/picture-uri) == "$still" ]] || fail "picture-uri not the still: $(get $bg/picture-uri)"
    [[ $(get $bg/picture-uri-dark) == "$still" ]] || fail "picture-uri-dark not the still"
    [[ $(get $bg/picture-options) == "'zoom'" ]] || fail "picture-options not zoom"
    [[ -f $HOME/.config/animated-space-background/enabled ]] || fail "opt-in marker missing"
    grep -q "daemon:" "$WORK/out" || fail "wallpaper not started"
    pkill -f "$WORK/animated-space-background run" 2>/dev/null || true
    # The refresh alternates between two files; the other one is still ours.
    dconf write /$bg/picture-uri "'file://$HOME/.local/share/animated-space-background/wallpaper-b.png'"
    "${qe[@]}" disable >"$WORK/out" 2>&1 || { cat "$WORK/out"; fail "disable (GNOME 46) failed"; }
    cat "$WORK/out"
    [[ $(get $bg/picture-uri) == "$mine" ]] || fail "user's background not restored"
    [[ -z $(get $bg/picture-uri-dark) && -z $(get $bg/picture-options) ]] || fail "dark/options not reset"
    [[ -e $HOME/.config/animated-space-background/enabled ]] && fail "opt-in marker left behind"
    grep -q "gnome-extensions" "$WORK/calls.46" 2>/dev/null && fail "GNOME 46 touched extensions"
    pass "GNOME 46: still as the background, restored with the alternating file counted as ours"

    # A background set by 0.2.6 (no record) is recorded as GNOME's default.
    dconf write /$bg/picture-uri "$still"
    "${qe[@]}" enable --desktop >/dev/null 2>&1 || fail "enable over a 0.2.6 background failed"
    grep -qP "\tpicture-uri\t-\t=" "$HOME/.local/share/animated-space-background/gnome-backup/manifest" ||
        fail "0.2.6 background recorded as the user's own"
    "${qe[@]}" disable >/dev/null 2>&1 || fail "disable failed"
    [[ -z $(get $bg/picture-uri) ]] || fail "0.2.6 background not reset to the default"
    pkill -f "$WORK/animated-space-background run" 2>/dev/null || true
    pass "a background left by 0.2.6 goes back to GNOME's default"

    # The login screen is opt-in and needs a supported display manager.
    if "${qe[@]}" enable --greeter >"$WORK/out" 2>&1; then fail "--greeter without a display manager succeeded"; fi
    grep -q "login screen:" "$WORK/out" || fail "greeter failure not explained"
    pass "--greeter without GDM fails with a reason"
}

if [[ ${QE_INNER:-} == 1 ]]; then
    user_checks
    exit 0
fi

# ---------------------------------------------------------------------------
repo=$(cd "$(dirname "$0")/.." && pwd)
bin=$(readlink -f "${1:-target/release/animated-space-background}")
system=0
[[ ${2:-} == --system ]] && system=1
for t in dbus-run-session dconf gsettings; do
    command -v "$t" >/dev/null || fail "$t missing (dbus-daemon, dconf-cli, libglib2.0-bin)"
done
for sch in org.gnome.desktop.session org.gnome.settings-daemon.plugins.power org.gnome.shell; do
    gsettings list-keys "$sch" >/dev/null 2>&1 || fail "schema $sch missing"
done
work=$(mktemp -d /var/tmp/qe-gnome.XXXXXX)
trap 'pkill -f "$work/animated-space-background run" 2>/dev/null || true; rm -rf "$work"' EXIT
mkdir -p "$work/bin" "$work/h" "$work/run"
cp "$bin" "$work/animated-space-background"
cat >"$work/bin/gnome-shell" <<'EOF'
#!/bin/sh
echo "GNOME Shell $(cat "$WORK/version").0"
EOF
cat >"$work/bin/gnome-extensions" <<'EOF'
#!/bin/sh
# Edits enabled-extensions the way gnome-extensions does.
echo "gnome-extensions $*" >>"$WORK/calls"
[ "$(cat "$WORK/version")" -lt 47 ] && echo "gnome-extensions $*" >>"$WORK/calls.46"
k=/org/gnome/shell/enabled-extensions
cur=$(dconf read $k)
case "$cur" in ''|'@as []') cur='[]' ;; esac
case "$1" in
  enable) case "$cur" in *"'$2'"*) ;; '[]') dconf write $k "['$2']" ;; *) dconf write $k "${cur%]}, '$2']" ;; esac ;;
  disable) new=$(printf '%s' "$cur" | sed "s/, '$2'//; s/'$2', //; s/'$2'//")
           if [ "$new" = '[]' ]; then dconf write $k '@as []'; else dconf write $k "$new"; fi ;;
esac
EOF
printf '#!/bin/sh\necho "sudo $*" >>"$WORK/calls"\n' >"$work/bin/sudo"
chmod +x "$work/bin/"*
touch "$work/calls"

as_user=()
if [[ $(id -u) == 0 ]]; then
    chown -R 65534:65534 "$work"
    chmod 755 "$work"
    as_user=(setpriv --reuid 65534 --regid 65534 --clear-groups)
fi
chmod 700 "$work/run"
"${as_user[@]}" env -i PATH="$work/bin:/usr/bin:/bin" HOME="$work/h" XDG_RUNTIME_DIR="$work/run" \
    XDG_CURRENT_DESKTOP=GNOME XDG_SESSION_TYPE=wayland WORK="$work" REPO="$repo" QE_INNER=1 \
    dbus-run-session -- bash "$repo/tools/ci-gnome-check.sh" </dev/null

[[ $system == 1 ]] || { echo "user-side GNOME checks passed (run with --system for the login screen)"; exit 0; }

# ---------------------------------------------------------------------------
# Root side: the GDM login screen.
root=()
[[ $(id -u) == 0 ]] || root=(sudo -n)
dm=/etc/systemd/system/display-manager.service
ubuntu_schema=/usr/share/glib-2.0/schemas/com.ubuntu.login-screen.gschema.xml
extdir=/usr/share/gnome-shell/extensions/$uuid
for f in "$dm" /usr/share/gdm /etc/dconf/db/gdm.d /etc/dconf/db/gdm /var/lib/gdm3 /var/lib/animated-space-background "$extdir"; do
    [[ -e $f ]] && fail "$f exists; --system needs a machine without a display manager"
done
had_schema=0
[[ -e $ubuntu_schema ]] && had_schema=1
cleanup_system() {
    "${root[@]}" rm -rf "$dm" /usr/share/gdm /etc/dconf/db/gdm.d /etc/dconf/db/gdm /var/lib/gdm3 \
        /var/lib/animated-space-background "$extdir"
    if [[ $had_schema == 1 && -e $ubuntu_schema.qe-aside ]]; then
        "${root[@]}" mv "$ubuntu_schema.qe-aside" "$ubuntu_schema"
    elif [[ $had_schema == 0 ]]; then
        "${root[@]}" rm -f "$ubuntu_schema"
    fi
}
trap 'cleanup_system; rm -rf "$work"' EXIT
greeter() { "${root[@]}" env -i PATH="$work/bin:/usr/bin:/bin" HOME=/root WORK="$work" "$work/animated-space-background" greeter "$@"; }
# What GDM would read: the compiled database, through a profile naming it.
gdm_read() { DCONF_PROFILE="$work/gdm-profile" dconf read "$1"; }

# Ubuntu: generate-config compiles /usr/share/gdm/dconf into GDM's file-db,
# and gnome-shell's Ubuntu patch reads com.ubuntu.login-screen (GNOME 46 here,
# so the extension is not needed).
echo 46 >"$work/version"
"${root[@]}" mkdir -p /etc/systemd/system /usr/share/gdm/dconf /var/lib/gdm3 "$(dirname "$ubuntu_schema")"
"${root[@]}" ln -s /usr/lib/systemd/system/gdm3.service "$dm"
[[ $had_schema == 1 ]] || "${root[@]}" touch "$ubuntu_schema"
printf '[org/gnome/desktop/session]\nsession-name='"'"'gnome-login'"'"'\n' |
    "${root[@]}" tee /usr/share/gdm/dconf/00-upstream-settings >/dev/null
printf '[com/ubuntu/login-screen]\nbackground-color='"'"'#123456'"'"'\n' |
    "${root[@]}" tee /usr/share/gdm/dconf/90-debian-settings >/dev/null
printf '#!/bin/sh\nset -e\ndconf compile /var/lib/gdm3/greeter-dconf-defaults /usr/share/gdm/dconf\n' |
    "${root[@]}" tee /usr/share/gdm/generate-config >/dev/null
"${root[@]}" chmod +x /usr/share/gdm/generate-config
printf 'file-db:/var/lib/gdm3/greeter-dconf-defaults\n' >"$work/gdm-profile"
greeter enable --size 1280x720 --mode classic | tee "$work/out"
file /var/lib/animated-space-background/greeter.png | grep -q "PNG image data, 1280 x 720" || fail "greeter image not rendered"
[[ $(stat -c %a /var/lib/animated-space-background/greeter.png) == 644 && $(stat -c %a /var/lib/animated-space-background) == 755 ]] ||
    fail "greeter image not readable by the gdm user"
[[ $(gdm_read /com/ubuntu/login-screen/background-picture-uri) == "'file:///var/lib/animated-space-background/greeter.png'" ]] ||
    fail "compiled GDM database lacks the Ubuntu login-screen picture"
[[ $(gdm_read /com/ubuntu/login-screen/background-size) == "'cover'" ]] || fail "background-size not cover"
[[ $(gdm_read /com/ubuntu/login-screen/background-color) == "'#123456'" ]] || fail "other GDM settings lost"
[[ -z $(gdm_read /org/gnome/shell/enabled-extensions) ]] || fail "Ubuntu path enabled the extension"
greeter disable | tee "$work/out"
[[ -e /usr/share/gdm/dconf/95-animated-space-background ]] && fail "Ubuntu keyfile not removed"
[[ -z $(gdm_read /com/ubuntu/login-screen/background-picture-uri) ]] || fail "picture still compiled in"
pass "GDM (Ubuntu): login-screen picture compiled into GDM's database, removed again"

# EL: a system-db for gdm fed from /etc/dconf/db/gdm.d by `dconf update`;
# GNOME 48 without Ubuntu's patch, so the extension runs in GDM.
cleanup_system
[[ $had_schema == 1 ]] && "${root[@]}" mv "$ubuntu_schema" "$ubuntu_schema.qe-aside"
echo 48 >"$work/version"
"${root[@]}" mkdir -p /etc/systemd/system /etc/dconf/db/gdm.d "$extdir"
"${root[@]}" ln -s /usr/lib/systemd/system/gdm.service "$dm"
"${root[@]}" cp "$repo/integrations/gnome-shell/$uuid/metadata.json" "$extdir/"
printf '[org/gnome/shell]\nenabled-extensions=['"'"'site@example.org'"'"']\n' |
    "${root[@]}" tee /etc/dconf/db/gdm.d/50-site >/dev/null
printf 'file-db:/etc/dconf/db/gdm\n' >"$work/gdm-profile"
greeter enable --size 1280x720 --mode real | tee "$work/out"
[[ $(gdm_read /org/gnome/shell/enabled-extensions) == "['$uuid', 'site@example.org']" ]] ||
    fail "compiled GDM database: extensions are $(gdm_read /org/gnome/shell/enabled-extensions)"
greeter disable | tee "$work/out"
[[ -e /etc/dconf/db/gdm.d/95-animated-space-background ]] && fail "EL keyfile not removed"
[[ $(gdm_read /org/gnome/shell/enabled-extensions) == "['site@example.org']" ]] || fail "site extension lost"
pass "GDM (EL): extension enabled in GDM's database next to the site's, removed again"

# GNOME 40 without Ubuntu's patch (EL9): refused, nothing written.
echo 40 >"$work/version"
if greeter enable --size 1280x720 >"$work/out" 2>&1; then fail "GDM on GNOME 40 accepted"; fi
grep -q "GNOME 40" "$work/out" || fail "GNOME 40 refusal not explained"
[[ -e /etc/dconf/db/gdm.d/95-animated-space-background || -e /var/lib/animated-space-background/greeter.png ]] && fail "GNOME 40 left files"
pass "GDM on GNOME 40 is refused and leaves nothing behind"

# Someone else's file under our name is never touched.
echo 48 >"$work/version"
printf '[org/gnome/shell]\nenabled-extensions=@as []\n' | "${root[@]}" tee /etc/dconf/db/gdm.d/95-animated-space-background >/dev/null
if greeter enable --size 1280x720 >"$work/out" 2>&1; then fail "foreign keyfile overwritten"; fi
grep -q "not written by animated-space-background" "$work/out" || fail "foreign keyfile refusal not explained"
pass "a foreign keyfile is left alone"
echo "all GNOME checks passed"
