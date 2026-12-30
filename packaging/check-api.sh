#!/usr/bin/env bash
# Fail if a library crate's public API breaks code written against the
# baseline (packaging/api-baseline). Needs cargo-semver-checks on PATH and the
# baseline commit in the local history.
#
# While the version is compatible with the baseline's (0.2.x with 0.2.y), only
# breaks fail; additions pass. After a bump to an incompatible version (0.3.0)
# breaks are allowed, and the baseline should move to that version.
#
# stavro-graphics-host re-exports its code from stavro-application, and
# cargo-semver-checks does not look into other crates: it would report every
# item as removed. So the host is compared as one crate made of both real
# sources: the host's lib.rs with the companion as a module in it.
#
# usage: packaging/check-api.sh [--self-test] [baseline-rev]
#   --self-test  in a copy, remove a re-export from the host and rename a
#                function in the companion; fail unless both are reported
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

if git cat-file -e "$rev:application/src/lib.rs" 2>/dev/null; then
  echo "error: the host of baseline $rev is an adapter too, so comparing with it" >&2
  echo "would check nothing. Join its sources as below, or drop the host." >&2
  exit 1
fi

# The host and the companion as one crate, outside the workspace.
flat=target/api-host
rm -rf "$flat"
mkdir -p "$flat/src"
cp Cargo.lock "$flat/"
cp host/src/lib.rs "$flat/src/lib.rs"
cp -R application/src "$flat/src/stavro_application"
mv "$flat/src/stavro_application/lib.rs" "$flat/src/stavro_application/mod.rs"
echo 'mod stavro_application;' >> "$flat/src/lib.rs"
cat > "$flat/Cargo.toml" <<EOF
[package]
name = "stavro-graphics-host"
version = "$new"
edition = "2021"
publish = false
[dependencies]
stavro-graphics = { path = "../.." }
stavro-graphics-skia = { path = "../../skia" }
[workspace]
EOF

args=(--baseline-rev "$rev")
if [ "$(compat "$new")" = "$(compat "$old")" ]; then
  echo "API of $new against $old ($rev): breaks fail"
  args+=(--release-type minor)
else
  echo "API of $new against $old ($rev): an incompatible version, breaks are allowed"
  echo "Move packaging/api-baseline to $new once it is released, or nothing is checked."
fi
# One target directory, so that Skia is fetched and built once.
export CARGO_TARGET_DIR="$PWD/target"
host() { cargo semver-checks --manifest-path "$flat/Cargo.toml" -p stavro-graphics-host "$@"; }

if [ -n "$self_test" ]; then
  sed -i 's/, Stats}/}/' "$flat/src/lib.rs"
  sed -i 's/^pub fn live()/pub fn lively()/' "$flat/src/stavro_application/area.rs"
  if out="$(host --baseline-rev "$rev" --release-type minor 2>&1)"; then
    echo "error: two breaks in the host went unnoticed" >&2
    exit 1
  fi
  for item in 'struct stavro_graphics_host::Stats,' 'function stavro_graphics_host::area::live,'; do
    grep -qF "$item" <<< "$out" || { echo "$out"; echo "error: not reported: $item" >&2; exit 1; }
  done
  echo "self-test ok: a lost re-export and a renamed function are both reported"
  exit 0
fi

status=0
cargo semver-checks -p stavro-graphics -p stavro-graphics-skia "${args[@]}" || status=$?
host "${args[@]}" || status=$?
exit "$status"
