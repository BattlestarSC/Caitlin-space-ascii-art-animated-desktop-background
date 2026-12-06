#!/usr/bin/env bash
# Build animated-space-background-VERSION.tar.xz: the git tree plus vendored crates
# (cargo vendor), configured so `cargo build --frozen --offline` works in
# network-less builders (mock, sbuild).
#
# Usage: packaging/make-release-tarball.sh [OUTDIR]   (run from a git checkout)
# Set CARGO=cargo-1.80 on Ubuntu 24.04 (versioned toolchain).
set -euo pipefail
root=$(git rev-parse --show-toplevel)
cd "$root"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
outdir=$(realpath -m "${1:-dist}")
name="animated-space-background-$version"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

mkdir -p "$outdir"
git archive --format=tar --prefix="$name/" HEAD | tar -x -C "$work"
(
    cd "$work/$name"
    "${CARGO:-cargo}" vendor --locked --versioned-dirs vendor >/dev/null 2>"$work/vendor.log" \
        || { cat "$work/vendor.log" >&2; exit 1; }
    # Keep the MSRV resolver setting and add the vendored source replacement
    # (written explicitly: `cargo vendor --quiet` would not print it).
    cat >> .cargo/config.toml <<'CFG'

[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"
CFG
)
tar -C "$work" --sort=name --owner=0 --group=0 --numeric-owner \
    --mtime="@$(git log -1 --format=%ct)" -cJf "$outdir/$name.tar.xz" "$name"
echo "$outdir/$name.tar.xz"
