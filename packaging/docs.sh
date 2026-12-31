#!/usr/bin/env bash
# Build the API reference of the SDK crates, failing on any rustdoc warning, and
# pack it in dist/packages/docs. Both refuse an undocumented public item
# (#![warn(missing_docs)] under -D warnings). The companion and its adapter are
# held to the same rule by packaging/companion.sh.
set -euo pipefail
cd "$(dirname "$0")/.."

version="$(packaging/version.sh)"
target="${CARGO_TARGET_DIR:-target}/docs"
out=dist/packages/docs
name="stavro-graphics-docs-$version"

rm -rf "$target/doc" "$out"
RUSTDOCFLAGS="-D warnings" \
  cargo doc --locked --no-deps --all-features --target-dir "$target" \
  -p stavro-graphics -p stavro-graphics-skia

mkdir -p "$out"
for crate in stavro_graphics stavro_graphics_skia; do
  test -s "$target/doc/$crate/index.html"
done
echo '<!doctype html><meta http-equiv="refresh" content="0; url=stavro_graphics/index.html">' > "$target/doc/index.html"
rm -f "$target/doc/.lock"
tar czf "$out/$name.tar.gz" -C "$target" --transform "s,^doc,$name," doc
python3 -I packaging/identity.py write "$out" --version "$version" \
  --tool "rustc --version" --tool "cargo --version" "stavro-graphics-docs=$name.tar.gz"
