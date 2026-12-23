#!/usr/bin/env bash
# Print the version every package shares ([workspace.package] in Cargo.toml).
set -euo pipefail
v="$(sed -n '/^\[workspace\.package\]/,/^\[workspace\.dep/s/^version = "\(.*\)"/\1/p' "$(dirname "$0")/../Cargo.toml")"
[ -n "$v" ] || { echo "error: no [workspace.package] version in Cargo.toml" >&2; exit 1; }
echo "$v"
