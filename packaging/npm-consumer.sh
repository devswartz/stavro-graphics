#!/usr/bin/env bash
# Install the npm tarball into a clean project outside this repository,
# type-check a use of it and run it in headless Chromium.
#
# usage: packaging/npm-consumer.sh TARBALL_DIR WORK_DIR
#   STAVRO_INSTALL_BROWSER=1 also installs Playwright's Chromium (CI).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
tarballs="$(cd "$1" && pwd)"
work="$2"
case "$(realpath -m "$work")/" in
  "$(dirname "$here")"/*) echo "error: $work is inside this repository, so it proves nothing" >&2; exit 1 ;;
esac

python3 -I "$here/identity.py" check "$tarballs"
rm -rf "$work"
mkdir -p "$work"
cp "$here"/consumers/web/* "$work/"
cd "$work"
npm install --no-audit --no-fund --ignore-scripts "$tarballs"/*.tgz playwright@1.65.2 typescript@5.9.3
npx tsc --noEmit --strict --module nodenext --target es2022 --lib es2022,dom use.ts
if [ "${STAVRO_INSTALL_BROWSER:-0}" = 1 ]; then
  npx playwright install --with-deps chromium
fi
node run.mjs
