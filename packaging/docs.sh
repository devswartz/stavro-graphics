#!/usr/bin/env bash
# Build the API reference of the library crates, failing on any rustdoc
# warning, and pack it in dist/packages/docs. All three refuse an undocumented
# public item (#![warn(missing_docs)] under -D warnings).
set -euo pipefail
cd "$(dirname "$0")/.."

version="$(packaging/version.sh)"
target="${CARGO_TARGET_DIR:-target}/docs"
out=dist/packages/docs
name="stavro-graphics-docs-$version"

doc() {
  RUSTDOCFLAGS="-D warnings" \
    cargo doc --locked --no-deps --all-features --target-dir "$target" "$@"
}

rm -rf "$target/doc" "$out"
# The host's reference is inlined from stavro-application, and rustdoc checks
# comments only in their own crate. So check that crate too, but leave its
# pages out: it is experimental and not part of the library.
doc -p stavro-application
rm -rf "$target/doc"
doc -p stavro-graphics -p stavro-graphics-skia -p stavro-graphics-host

mkdir -p "$out"
for crate in stavro_graphics stavro_graphics_skia stavro_graphics_host; do
  test -s "$target/doc/$crate/index.html"
done
test -s "$target/doc/stavro_graphics_host/area/struct.DrawingArea.html"
echo '<!doctype html><meta http-equiv="refresh" content="0; url=stavro_graphics/index.html">' > "$target/doc/index.html"
rm -f "$target/doc/.lock"
tar czf "$out/$name.tar.gz" -C "$target" --transform "s,^doc,$name," doc
python3 -I packaging/identity.py write "$out" --version "$version" \
  --tool "rustc --version" --tool "cargo --version" "stavro-graphics-docs=$name.tar.gz"
