#!/usr/bin/env bash
# Build and run packaging/consumers/swift against the packed Swift package,
# in a clean folder outside this repository (macOS with Xcode).
#
# usage: packaging/swift-consumer.sh PACKAGE_DIR WORK_DIR
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
packages="$(cd "$1" && pwd)"
mkdir -p "$2"
work="$(cd "$2" && pwd -P)"
case "$work/" in
  "$(cd "$here/.." && pwd -P)"/*) echo "error: $work is inside this repository, so it proves nothing" >&2; exit 1 ;;
esac
version="$("$here/version.sh")"
kit="StavroGraphicsKit-$version"

python3 -I "$here/identity.py" check "$packages"
rm -rf "$work/StavroGraphicsKit" "$work/Consumer" "$work/remote"
mkdir "$work/remote"
unzip -q "$packages/$kit.zip" -d "$work"
mv "$work/$kit" "$work/StavroGraphicsKit"
cp -R "$here/consumers/swift" "$work/Consumer"

# The form for a Git repository must name exactly the binary that was packed.
# Its download exists only after a release, so SwiftPM only reads it here.
unzip -q "$packages/$kit-source.zip" -d "$work/remote"
sum="$(cd "$work/remote/$kit" && swift package compute-checksum "$packages/StavroGraphicsRust-$version.xcframework.zip")"
manifest="$(cd "$work/remote/$kit" && swift package dump-package)"
case "$manifest" in
  *"$sum"*) echo "the source package names the packed XCFramework" ;;
  *) echo "error: the source package does not carry checksum $sum" >&2; exit 1 ;;
esac

cd "$work/Consumer"
swift run consumer
xcodebuild -scheme PadConsumer -destination "generic/platform=iOS Simulator" \
  -derivedDataPath "$work/xcode" ARCHS=arm64 CODE_SIGNING_ALLOWED=NO -quiet build
echo "iOS simulator build ok"
