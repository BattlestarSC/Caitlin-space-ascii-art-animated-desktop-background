#!/usr/bin/env bash
# Build Debian/Ubuntu binary packages from the vendored release tarball.
# Usage: packaging/build-deb.sh [OUTDIR]  (needs dpkg-dev, debhelper and the Build-Depends)
set -euo pipefail
root=$(git rev-parse --show-toplevel)
out=$(realpath -m "${1:-$root/dist}")
tarball=$("$root/packaging/make-release-tarball.sh" "$out")
version=$(basename "$tarball" .tar.xz | sed 's/^animated-space-background-//')
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp "$tarball" "$work/animated-space-background_${version}.orig.tar.xz"
tar -C "$work" -xJf "$tarball"
cp -r "$root/packaging/debian" "$work/animated-space-background-$version/debian"
(cd "$work/animated-space-background-$version" && dpkg-buildpackage -us -uc -b)
cp "$work"/*.deb "$out"/
ls -1 "$out"/*.deb
