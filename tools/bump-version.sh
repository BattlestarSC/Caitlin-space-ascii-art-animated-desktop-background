#!/usr/bin/env bash
# Set the release version at every site that must match before tagging
# (AGENTS.md §5 "Version bump checklist"), in one step:
#
#   tools/bump-version.sh 0.2.5 "What changed, one line for the changelogs"
#
# Updates Cargo.toml and Cargo.lock, the RPM spec (Version and %changelog),
# debian/changelog, the Plasma metadata, the install.md examples and the man
# pages' .TH lines. `cargo test` (src/version_tests.rs) fails if any of them
# disagree with Cargo.toml.
#
# Then: add a section to docs/setup/upgrading.md if users must re-run
# anything, commit, open a PR, and tag the merge commit:
#   git tag -a vX.Y.Z -m "animated-space-background X.Y.Z" origin/main && git push origin vX.Y.Z
set -euo pipefail

new=${1:-}
msg=${2:-}
if [[ ! $new =~ ^[0-9]+\.[0-9]+\.[0-9]+$ || -z $msg ]]; then
    echo "usage: $0 X.Y.Z \"changelog line\"" >&2
    exit 2
fi
cd "$(dirname "$0")/.."
old=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
# A release that was half-bumped (only Cargo.toml edited) is finished from
# the version the other files still carry.
prev=$(sed -n 's/^Version: *//p' packaging/rpm/animated-space-background.spec)
if [[ $prev == "$new" ]]; then
    echo "packaging already says $new; nothing to do" >&2
    exit 1
fi
echo "bumping $prev -> $new (Cargo.toml had $old)"

sed -i "0,/^version = \".*\"/s//version = \"$new\"/" Cargo.toml
cargo update --offline -p animated-space-background >/dev/null 2>&1 || cargo update -p animated-space-background

today_rpm=$(LC_ALL=C date -u '+%a %b %d %Y')
today_deb=$(LC_ALL=C date -u -R)
spec=packaging/rpm/animated-space-background.spec
sed -i "s/^Version:\( *\).*/Version:\1$new/" "$spec"
python3 -I - "$spec" "$new" "$today_rpm" "$msg" <<'EOF'
import sys
path, ver, day, msg = sys.argv[1:]
s = open(path).read()
entry = f"%changelog\n* {day} Animated Space Background packagers - {ver}-1\n- {msg}\n\n"
assert s.count("%changelog\n") == 1
open(path, "w").write(s.replace("%changelog\n", entry, 1))
EOF

{
    printf 'animated-space-background (%s-1) unstable; urgency=medium\n\n  * %s\n\n' "$new" "$msg"
    printf ' -- BattlestarSC <BattlestarSC@users.noreply.github.com>  %s\n\n' "$today_deb"
    cat packaging/debian/changelog
} >packaging/debian/changelog.new
mv packaging/debian/changelog.new packaging/debian/changelog

sed -i "s/\"Version\": \"[^\"]*\"/\"Version\": \"$new\"/" \
    integrations/plasma/com.github.battlestarsc.animatedspacebackground/metadata.json

sed -i "s/$(printf '%s' "$prev" | sed 's/\./\\./g')/$new/g" docs/setup/install.md
sed -i "/^\.TH /s/\"animated-space-background [0-9.]*\"/\"animated-space-background $new\"/; /^\.TH /s/ [0-9]\{4\}-[0-9]\{2\}-[0-9]\{2\} / $(date -u +%F) /" docs/man/*.[157]

echo "done. Review with: git diff --stat"
