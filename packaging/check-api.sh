#!/usr/bin/env bash
# Fail if the public API of an SDK crate (stavro-graphics, stavro-graphics-skia)
# breaks code written against the baseline (packaging/api-baseline). Needs
# cargo-semver-checks on PATH and the baseline commit in the local history.
#
# While the version is compatible with the baseline's (0.3.x with 0.3.y), only
# breaks fail; additions pass. After a bump to an incompatible version (0.4.0)
# this comparison allows breaks, so the self-test fails until the baseline
# moves to that version.
#
# stavro-graphics-sdk only re-exports the two; packaging/check-backend.py holds
# its list to theirs.
#
# usage: packaging/check-api.sh [--self-test] [baseline-rev]
#   --self-test  in a copy, make a public method of each crate private; fail unless
#                the same comparison rejects both
set -euo pipefail
cd "$(dirname "$0")/.."

self_test=
if [ "${1:-}" = --self-test ]; then
  self_test=1
  shift
fi
rev="${1:-$(sed '/^#/d;/^$/d' packaging/api-baseline)}"

if ! git cat-file -e "$rev^{commit}" 2>/dev/null; then
  echo "error: baseline $rev is not in this clone. Fetch the full history; if a" >&2
  echo "squash or rebase dropped the commit, point packaging/api-baseline at the" >&2
  echo "commit that replaced it (docs/PACKAGING.md)." >&2
  exit 1
fi

# The workspace version in a root manifest on stdin.
version() { sed -n '/^\[workspace\.package\]/,/^\[workspace\]/s/^version = "\(.*\)"/\1/p'; }
# The part Cargo's compatibility rule compares: 1.2.3 -> 1, 0.2.3 -> 0.2.
compat() { case "$1" in 0.*) echo "$1" | cut -d. -f1,2 ;; *) echo "${1%%.*}" ;; esac; }

new="$(version < Cargo.toml)"
old="$(git show "$rev:Cargo.toml" | version)"
if [ -z "$new" ] || [ -z "$old" ]; then
  echo "error: no [workspace.package] version (now: '$new', baseline: '$old')" >&2
  exit 1
fi

args=(-p stavro-graphics -p stavro-graphics-skia --baseline-rev "$rev")
if [ "$(compat "$new")" = "$(compat "$old")" ]; then
  echo "API of $new against $old ($rev): breaks fail"
  args+=(--release-type minor)
else
  echo "API of $new against $old ($rev): an incompatible version, breaks are allowed"
  echo "Move packaging/api-baseline to a commit with version $new, or nothing is checked."
fi
# One target directory, so that Skia is fetched and built once.
export CARGO_TARGET_DIR="$PWD/target"

if [ -z "$self_test" ]; then
  exec cargo semver-checks "${args[@]}"
fi

copy=target/api-copy
rm -rf "$copy"
mkdir -p "$copy"
git ls-files -z --cached --others --exclude-standard -- . ':!:proofs' |
  tar c --null --ignore-failed-read --files-from=- | tar x -C "$copy"
# Hidden, not removed: the renderer's rustdoc compiles the core, which may call
# its own method.
hide() {
  [ "$(grep -c "pub fn $2(" "$copy/$1")" = 1 ] || { echo "error: no single $2 in $1" >&2; exit 1; }
  sed -i "s/pub fn $2(/pub(crate) fn $2(/" "$copy/$1"
}
hide src/lib.rs contains
hide skia/src/raster.rs encode_png
if out="$(cargo semver-checks --manifest-path "$copy/Cargo.toml" "${args[@]}" 2>&1)"; then
  echo "$out"
  echo "error: a break in each crate went unnoticed" >&2
  exit 1
fi
for item in 'Rect::contains,' 'RasterSurface::encode_png,'; do
  grep -qF "$item" <<< "$out" || { echo "$out"; echo "error: not reported: $item" >&2; exit 1; }
done
echo "self-test ok: a public method made private in each crate is reported"
