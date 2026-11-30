#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Build the macOS app for testing: Cruncha.app and a .dmg, unsigned (ad-hoc), for this Mac's
# architecture. Windows and Linux test packages are built on GitHub (.github/workflows/package.yml).
#
#   scripts/build-app.sh          # the .app and the .dmg
#   scripts/build-app.sh --app    # only the .app (quicker)
#
# This is a release build: the first one takes a long time (DataFusion, Typst, wasmtime), and it
# builds into target/release, apart from the dev build `scripts/run-app.sh` uses. An app copied
# to another Mac is quarantined by Gatekeeper because it isn't signed by a developer ID: open it
# with right-click → Open the first time.

set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
bundles="app,dmg"
if [ "${1:-}" = "--app" ]; then
    bundles="app"
elif [ $# -gt 0 ]; then
    echo "usage: scripts/build-app.sh [--app]" >&2
    exit 2
fi

[ "$(uname -s)" = "Darwin" ] || { echo "This script builds the macOS app; see .github/workflows/package.yml for the others." >&2; exit 1; }
command -v cargo >/dev/null || { echo "cargo isn't on PATH." >&2; exit 1; }
command -v npm >/dev/null || { echo "npm isn't on PATH." >&2; exit 1; }

cd "$root/app"
if [ ! -d node_modules ] || [ package-lock.json -nt node_modules ]; then
    npm ci
fi
npm run tauri build -- --bundles "$bundles"

out="$root/target/release/bundle"
echo
echo "Built:"
ls -d "$out"/macos/*.app 2>/dev/null || true
ls "$out"/dmg/*.dmg 2>/dev/null || true
