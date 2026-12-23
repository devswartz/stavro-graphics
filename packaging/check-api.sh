#!/usr/bin/env bash
# Fail if a library crate's public API breaks code written against the
# baseline (packaging/api-baseline). Needs cargo-semver-checks on PATH and the
# baseline commit in the local history.
#
# While the version is compatible with the baseline's (0.2.x with 0.2.y), only
# breaks fail; additions pass. After a bump to an incompatible version (0.3.0)
# breaks are allowed, and the baseline should move to that version.
#
# usage: packaging/check-api.sh [baseline-rev]
set -euo pipefail
cd "$(dirname "$0")/.."

crates=(stavro-graphics stavro-graphics-host stavro-graphics-skia)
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

args=(--baseline-rev "$rev")
for c in "${crates[@]}"; do args+=(-p "$c"); done
if [ "$(compat "$new")" = "$(compat "$old")" ]; then
  echo "API of $new against $old ($rev): breaks fail"
  args+=(--release-type minor)
else
  echo "API of $new against $old ($rev): an incompatible version, breaks are allowed"
  echo "Move packaging/api-baseline to $new once it is released, or nothing is checked."
fi
exec cargo semver-checks "${args[@]}"
