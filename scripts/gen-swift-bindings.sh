#!/usr/bin/env bash
# Generate the Swift bindings for stavro-graphics-ffi with the pinned
# uniffi-bindgen (library mode, from the host cdylib).
#   ./scripts/gen-swift-bindings.sh            write into apple/StavroGraphicsKit
#   ./scripts/gen-swift-bindings.sh --check    regenerate and fail if the
#                                              committed copy has drifted
# The output is identical on Linux and macOS: it depends only on the
# metadata UniFFI embeds in the library, not on the host.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"
kit="$root/apple/StavroGraphicsKit"
swift_dir="$kit/Sources/StavroGraphicsFFI"
c_dir="$kit/Generated/include"

cargo build --locked -p stavro-graphics-ffi --lib
target_dir="${CARGO_TARGET_DIR:-$root/target}"
case "$(uname -s)" in
  Darwin) lib="$target_dir/debug/libstavro_graphics_ffi.dylib" ;;
  *) lib="$target_dir/debug/libstavro_graphics_ffi.so" ;;
esac
[ -f "$lib" ] || { echo "error: $lib not built" >&2; exit 1; }

out="$(mktemp -d)"
trap 'rm -rf "$out"' EXIT
cargo run --locked -q -p stavro-graphics-uniffi-bindgen --bin uniffi-bindgen -- \
  generate --library "$lib" --language swift --out-dir "$out"

for f in stavro_graphics_ffi.swift stavro_graphics_ffiFFI.h stavro_graphics_ffiFFI.modulemap; do
  [ -s "$out/$f" ] || { echo "error: uniffi-bindgen did not write $f" >&2; exit 1; }
done
# XCFramework headers must carry the module map as module.modulemap.
mv "$out/stavro_graphics_ffiFFI.modulemap" "$out/module.modulemap"

if [ "${1:-}" = "--check" ]; then
  rc=0
  diff -u "$swift_dir/stavro_graphics_ffi.swift" "$out/stavro_graphics_ffi.swift" || rc=1
  diff -u "$c_dir/stavro_graphics_ffiFFI.h" "$out/stavro_graphics_ffiFFI.h" || rc=1
  diff -u "$c_dir/module.modulemap" "$out/module.modulemap" || rc=1
  if [ $rc -ne 0 ]; then
    echo "error: committed Swift bindings are stale; run scripts/gen-swift-bindings.sh" >&2
    exit 1
  fi
  echo "Swift bindings match the Rust API."
  exit 0
fi

mkdir -p "$swift_dir" "$c_dir"
cp "$out/stavro_graphics_ffi.swift" "$swift_dir/"
cp "$out/stavro_graphics_ffiFFI.h" "$out/module.modulemap" "$c_dir/"
echo "Wrote $swift_dir/stavro_graphics_ffi.swift and $c_dir/{stavro_graphics_ffiFFI.h,module.modulemap}"
