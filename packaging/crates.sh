#!/usr/bin/env bash
# Package the SDK, its three crates, into dist/packages/crates, as crates.io would
# get them, and write their checksums and identity files.
#
# `cargo publish --dry-run` checks the manifests and the files, builds each
# crate from its own package against the other packages (not this tree), and
# stops before the upload. Nothing is published. It refuses uncommitted
# changes; pass --allow-dirty while working on the packages.
#
# usage: packaging/crates.sh [--allow-dirty]
set -euo pipefail
cd "$(dirname "$0")/.."

version="$(packaging/version.sh)"
# In dependency order. packaging/check-sdk.py checks that nothing else gets in.
crates=(stavro-graphics stavro-graphics-skia stavro-graphics-sdk)
out=dist/packages/crates

# The crates in folders carry their own copy of the licences.
for dir in skia sdk; do
  cmp LICENSE-MIT "$dir/LICENSE-MIT"
  cmp LICENSE-APACHE "$dir/LICENSE-APACHE"
done

# Cargo treats a registry package as unchanged while its version is, and the
# dry run hands it our packages through a temporary registry. Clear what an
# earlier run left, or this one checks old code.
rm -rf "${CARGO_HOME:-$HOME/.cargo}"/registry/src/-*/stavro-graphics*-"$version"
target="$PWD/target/crates"
export CARGO_TARGET_DIR="$target"
rm -rf "$target/package" "$target"/debug/.fingerprint/stavro-graphics*

args=()
for c in "${crates[@]}"; do args+=(-p "$c"); done
cargo publish --dry-run --locked "$@" "${args[@]}"

rm -rf "$out"
mkdir -p "$out"
artifacts=()
for c in "${crates[@]}"; do
  file="$c-$version.crate"
  found="$(find "$target/package" -name "$file" -print -quit)"
  [ -n "$found" ] || { echo "error: cargo left no $file" >&2; exit 1; }
  cp "$found" "$out/"
  artifacts+=("$c=$file")
done
python3 -I packaging/identity.py write "$out" --version "$version" \
  --tool "rustc --version" --tool "cargo --version" "${artifacts[@]}"
