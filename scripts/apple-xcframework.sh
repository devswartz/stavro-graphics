#!/usr/bin/env bash
# Build stavro-graphics-ffi as static libraries for Apple targets and wrap
# them, with the UniFFI C header and module map, in an XCFramework that the
# StavroGraphicsKit Swift package consumes as a binary target.
#
#   ./scripts/apple-xcframework.sh
#       default targets: aarch64-apple-darwin aarch64-apple-ios aarch64-apple-ios-sim
#   STAVRO_APPLE_TARGETS="x86_64-apple-darwin aarch64-apple-ios" ./scripts/apple-xcframework.sh
#       any subset; several targets for one platform are merged with lipo
#       (e.g. aarch64-apple-darwin + x86_64-apple-darwin -> universal macOS slice)
#
# Output: apple/StavroGraphicsKit/Frameworks/StavroGraphicsRust.xcframework
# Requires macOS with Xcode (xcodebuild, lipo) and rustup targets installed.
# Skia comes from the skia-binaries prebuilt for each target; the feature pin
# in skia/Cargo.toml selects a key that is published for all of them.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"
[ "$(uname -s)" = Darwin ] || { echo "error: apple-xcframework.sh needs macOS + Xcode" >&2; exit 1; }

targets="${STAVRO_APPLE_TARGETS:-aarch64-apple-darwin aarch64-apple-ios aarch64-apple-ios-sim}"
profile="${STAVRO_PROFILE:-release}"
target_dir="${CARGO_TARGET_DIR:-$root/target}"
kit="$root/apple/StavroGraphicsKit"
headers="$kit/Generated/include"
out="$kit/Frameworks/StavroGraphicsRust.xcframework"
lib=libstavro_graphics_ffi.a

# Keep the Rust objects at or below the apps' deployment targets
# (apple/project.yml) so the linker does not warn about newer objects.
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-14.0}"
export IPHONEOS_DEPLOYMENT_TARGET="${IPHONEOS_DEPLOYMENT_TARGET:-17.0}"

for f in stavro_graphics_ffiFFI.h module.modulemap; do
  [ -s "$headers/$f" ] || { echo "error: $headers/$f missing; run scripts/gen-swift-bindings.sh" >&2; exit 1; }
done

installed="$(rustup target list --installed)"
for t in $targets; do
  echo "$installed" | /usr/bin/grep -qx "$t" || { echo "error: rustup target $t not installed (rustup target add $t)" >&2; exit 1; }
done

macos=() ios=() sim=()
for t in $targets; do
  start=$(date +%s)
  echo "== cargo rustc --target $t ($profile)"
  cargo rustc --locked -p stavro-graphics-ffi --lib --crate-type staticlib \
    --profile "$profile" --target "$t" -- --print native-static-libs
  a="$target_dir/$t/$profile/$lib"
  [ -s "$a" ] || { echo "error: $a not produced" >&2; exit 1; }
  echo "== $t done in $(( $(date +%s) - start ))s: $(du -h "$a" | cut -f1)"
  case "$t" in
    *-apple-darwin) macos+=("$a") ;;
    *-apple-ios-sim|x86_64-apple-ios) sim+=("$a") ;;
    *-apple-ios) ios+=("$a") ;;
    *) echo "error: unsupported target $t" >&2; exit 1 ;;
  esac
done

work="$target_dir/xcframework-work"
rm -rf "$work" "$out"
args=()
slice() { # name, libs...
  local name="$1"; shift
  [ $# -gt 0 ] || return 0
  mkdir -p "$work/$name/Headers"
  cp "$headers/stavro_graphics_ffiFFI.h" "$headers/module.modulemap" "$work/$name/Headers/"
  if [ $# -eq 1 ]; then cp "$1" "$work/$name/$lib"; else lipo -create "$@" -output "$work/$name/$lib"; fi
  lipo -info "$work/$name/$lib"
  args+=(-library "$work/$name/$lib" -headers "$work/$name/Headers")
}
slice macos ${macos[@]+"${macos[@]}"}
slice ios ${ios[@]+"${ios[@]}"}
slice ios-sim ${sim[@]+"${sim[@]}"}

mkdir -p "$(dirname "$out")"
xcodebuild -create-xcframework "${args[@]}" -output "$out"
echo "XCFramework: $out"
/usr/bin/plutil -p "$out/Info.plist" | /usr/bin/grep -E "LibraryIdentifier|SupportedPlatform\"|SupportedArchitectures" -A0 || true
