#!/usr/bin/env bash
# Check the experimental companion (stavro-application) and its adapter
# (stavro-graphics-host). Neither is part of the SDK, so nothing else in
# packaging/ looks at them. Runs on Linux, macOS and Windows (Git Bash).
#
# The last part is a project of its own, packaging/consumers/companion, which
# uses the companion the way a program outside this repository has to: from a
# checkout.
set -euo pipefail
cd "$(dirname "$0")/.."

crates=(-p stavro-application -p stavro-graphics-host)
for dir in application host; do
  cmp LICENSE-MIT "$dir/LICENSE-MIT"
  cmp LICENSE-APACHE "$dir/LICENSE-APACHE"
done

set -x
cargo fmt --check "${crates[@]}"
cargo clippy --locked --all-targets "${crates[@]}" -- -D warnings
cargo build --locked --all-targets "${crates[@]}"
cargo test --locked "${crates[@]}"
cargo run --locked -p stavro-application --example embed
RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --all-features "${crates[@]}"
{ set +x; } 2>/dev/null

# With this repository's locked dependencies, and without leaving a lock file
# in the tree.
consumer=target/companion-consumer
rm -rf "$consumer"
mkdir -p "$consumer"
cp -R packaging/consumers/companion/src Cargo.lock "$consumer/"
sed 's,"\.\./\.\./\.\.,"../..,' packaging/consumers/companion/Cargo.toml > "$consumer/Cargo.toml"
CARGO_TARGET_DIR="$PWD/target" cargo run --manifest-path "$consumer/Cargo.toml"
