#!/usr/bin/env bash
# Render the Plasma plugin's AsciiView (Qt Quick + the compiled shader) under
# a headless sway session and compare it with animated-space-background's CPU render of
# the same grid. Then, while the view runs, a new process republishes with
# another font_scale (a daemon restart plus a config change): the view must
# pick up the new grid and the rewritten atlas and match the CPU again.
# Phase 3 starts a view while the grid folder does not exist (the order at
# every login and right after `enable`), then publishes: the view must go
# live by itself (FolderListModel cannot watch a missing folder; the view
# rescans until it is live).
# Used by CI; needs sway, grim, Qt 6 QML + Wayland, Mesa.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
export XDG_RUNTIME_DIR="$work/xdg"
mkdir -m 0700 -p "$XDG_RUNTIME_DIR"
WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman sway -c /dev/null >"$work/sway.log" 2>&1 &
sway_pid=$!
trap 'kill $sway_pid 2>/dev/null; rm -rf "$work"' EXIT
for _ in $(seq 50); do
    WAYLAND_DISPLAY=$(ls "$XDG_RUNTIME_DIR" | grep -E '^wayland-[0-9]+$' | head -1 || true)
    [ -n "$WAYLAND_DISPLAY" ] && break
    sleep 0.2
done
export WAYLAND_DISPLAY
t=1794356000
"$root/target/release/animated-space-background" publish --size 1280x720 --time $t >/dev/null
"$root/target/release/animated-space-background" frame --size 1280x720 --time $t --out "$work/cpu.png" >/dev/null
cat >"$work/harness.qml" <<EOF
import QtQuick
import QtQuick.Window
import "file://$root/integrations/plasma/com.github.battlestarsc.animatedspacebackground/contents/ui"
Window {
    width: 1280; height: 720; visible: true
    AsciiView { id: v; width: 1280; height: 720 }
    // Phase 1 after the first grid has loaded; phase 2 once the script has
    // republished (a handshake, not fixed delays: Qt start-up time varies).
    property string stamp1: ""
    Timer {
        interval: 2500; running: true
        onTriggered: v.grabToImage(function(r) {
            stamp1 = v.atlasStamp;
            r.saveToFile("$work/qml.png");
            console.log("phase1 live=" + v.live + " stamp=" + stamp1);
            wait2.start();
        })
    }
    Timer {
        id: wait2
        interval: 250; repeat: true
        onTriggered: if (v.live && v.atlasStamp !== stamp1) { stop(); settle.start(); }
    }
    Timer {
        id: settle
        interval: 1500
        onTriggered: v.grabToImage(function(r) {
            r.saveToFile("$work/qml2.png");
            console.log("phase2 live=" + v.live + " stamp=" + v.atlasStamp);
            Qt.quit();
        })
    }
}
EOF
QT_QPA_PLATFORM=wayland timeout 60 /usr/lib/qt6/bin/qml "$work/harness.qml" &
qml_pid=$!
for _ in $(seq 200); do
    [ -s "$work/qml.png" ] && break
    sleep 0.2
done
[ -s "$work/qml.png" ] || { echo "phase 1 grab never happened"; exit 1; }
sleep 0.5
# Phase 2: a "restarted daemon" (new process) with font_scale 2.0. The
# grid number continues after the old ones and the atlas is rewritten.
printf 'font_scale = 2.0\n' >"$work/scaled.toml"
t2=$((t + 3600))
"$root/target/release/animated-space-background" publish --config "$work/scaled.toml" --size 1280x720 --time $t2 >/dev/null
"$root/target/release/animated-space-background" frame --config "$work/scaled.toml" --size 1280x720 --time $t2 --out "$work/cpu2.png" >/dev/null
ls "$XDG_RUNTIME_DIR/animated-space-background/grid"
wait $qml_pid

# Phase 3: the view starts before the daemon has created the grid folder.
rm -rf "$XDG_RUNTIME_DIR/animated-space-background"
cat >"$work/harness3.qml" <<EOF
import QtQuick
import QtQuick.Window
import "file://$root/integrations/plasma/com.github.battlestarsc.animatedspacebackground/contents/ui"
Window {
    width: 1280; height: 720; visible: true
    AsciiView { id: v; width: 1280; height: 720 }
    // The script copies go.png once it has published and rendered the CPU
    // reference; poll for it by reloading an Image.
    Image { id: go; cache: false; visible: false }
    Timer {
        id: poll
        interval: 250; repeat: true; running: true
        onTriggered: {
            if (go.status === Image.Ready) { stop(); settle.start(); return; }
            go.source = "";
            go.source = "file://$work/go.png";
        }
    }
    Timer {
        id: settle
        interval: 1500
        onTriggered: v.grabToImage(function(r) {
            r.saveToFile("$work/qml3.png");
            console.log("phase3 live=" + v.live);
            Qt.quit();
        })
    }
}
EOF
QT_QPA_PLATFORM=wayland timeout 90 /usr/lib/qt6/bin/qml "$work/harness3.qml" &
qml_pid=$!
sleep 4
for i in 1 2 3; do
    "$root/target/release/animated-space-background" publish --size 1280x720 --time $((t + 7200 + i * 60)) >/dev/null
    sleep 2
done
t3=$((t + 7200 + 3 * 60))
"$root/target/release/animated-space-background" frame --size 1280x720 --time $t3 --out "$work/cpu3.png" >/dev/null
cp "$work/cpu3.png" "$work/go.png"
wait $qml_pid || true
[ -s "$work/qml3.png" ] || { echo "phase 3 grab never happened"; exit 1; }
python3 - "$work" <<'EOF'
import sys
from PIL import Image, ImageChops
w = sys.argv[1]
def worst(a, b):
    a = Image.open(a).convert("RGB"); b = Image.open(b).convert("RGB")
    assert a.size == b.size, (a.size, b.size)
    return max(e[1] for e in ImageChops.difference(a, b).getextrema())
first = worst(f"{w}/cpu.png", f"{w}/qml.png")
second = worst(f"{w}/cpu2.png", f"{w}/qml2.png")
third = worst(f"{w}/cpu3.png", f"{w}/qml3.png")
print("max channel difference GPU vs CPU:", first)
print("after restart + font_scale change:", second)
print("view started before the grid folder existed:", third)
sys.exit(0 if first <= 2 and second <= 2 and third <= 2 else 1)
EOF
