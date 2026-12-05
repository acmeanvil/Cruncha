#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Build the macOS app for testing: Cruncha.app and a .dmg, unsigned (ad-hoc), for this Mac's
# architecture. Windows and Linux test packages are built on GitHub (.github/workflows/package.yml).
#
#   scripts/build-app.sh          # the .app and a plain .dmg (the app and a link to /Applications)
#   scripts/build-app.sh --app    # only the .app (quicker)
#
# This is a release build: the first one takes a long time (DataFusion, Typst, wasmtime), and it
# builds into target/release, apart from the dev build `scripts/run-app.sh` uses. An app copied
# to another Mac is quarantined by Gatekeeper because it isn't signed by a developer ID: open it
# with right-click → Open the first time.

set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
dmg=true
if [ "${1:-}" = "--app" ]; then
    dmg=false
elif [ $# -gt 0 ]; then
    echo "usage: scripts/build-app.sh [--app]" >&2
    exit 2
fi

[ "$(uname -s)" = "Darwin" ] || { echo "This script builds the macOS app; see .github/workflows/package.yml for the others." >&2; exit 1; }
command -v cargo >/dev/null || { echo "cargo isn't on PATH." >&2; exit 1; }
command -v npm >/dev/null || { echo "npm isn't on PATH." >&2; exit 1; }

# Build where this script packages from: a CARGO_TARGET_DIR set in the shell would send the
# build elsewhere and leave an older app here to be packaged.
export CARGO_TARGET_DIR="$root/target"
started=$(date +%s)

cd "$root/app"
if [ ! -d node_modules ] || [ package-lock.json -nt node_modules ]; then
    npm ci
fi
npm run tauri build -- --bundles app

out="$root/target/release/bundle"
app="$out/macos/Cruncha.app"
[ -d "$app" ] || { echo "The build didn't produce $app." >&2; exit 1; }
if [ "$(stat -f %m "$app/Contents/MacOS/cruncha-app")" -lt "$started" ]; then
    echo "The app in $app is older than this build: refusing to package it." >&2
    exit 1
fi

# The .dmg is made here with hdiutil, not by Tauri's bundler: that one lays the window out by
# scripting Finder, which fails ("AppleEvent timed out") when Finder is busy or the terminal
# isn't allowed to control it. This one is plain: the app and a link to /Applications.
image=""
if $dmg; then
    version="$(sed -n 's/.*"version": *"\([^"]*\)".*/\1/p' "$root/app/src-tauri/tauri.conf.json" | head -1)"
    mkdir -p "$out/dmg"
    image="$out/dmg/Cruncha_${version}_$(uname -m).dmg"
    stage="$(mktemp -d "${TMPDIR:-/tmp}/cruncha-dmg.XXXXXX")"
    trap 'rm -rf "$stage"' EXIT
    cp -R "$app" "$stage/"
    ln -s /Applications "$stage/Applications"
    # A copy of the last image still mounted (opened for a test, not ejected) keeps its path:
    # macOS then won't open the new file at that path. Eject those first.
    hdiutil info | awk -v img="$image" '$1 == "image-path" { on = ($3 == img) } on && $1 ~ /^\/dev\/disk[0-9]+$/ { print $1 }' |
        while read -r dev; do hdiutil detach "$dev" -quiet || echo "Couldn't eject $dev (an old copy of the image); eject it in Finder." >&2; done
    rm -f "$image"
    hdiutil create -volname "Cruncha" -srcfolder "$stage" -fs HFS+ -format UDZO -ov "$image" >/dev/null
    # What a failed run of Tauri's bundler left beside the app.
    rm -f "$out"/macos/rw.*.Cruncha_*.dmg
fi

echo
echo "Built:"
echo "$app"
[ -z "$image" ] || echo "$image"
