#!/bin/sh
# EV Edit for macOS as a release's zip: target/dist/EVEdit-<version>-mac.zip, one app for Apple
# silicon and Intel Macs, signed with this Mac's Developer ID by tools/build-app.sh. It isn't
# notarized here: that's an upload to Apple, left to whoever publishes (see "Releasing" in
# README.md). Needs Rust's aarch64-apple-darwin and x86_64-apple-darwin targets.
#
#   tools/package-mac.sh          the zip, and the path to it on the last line
#
# Set CARGO_TARGET_DIR to build somewhere else.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
version=$(sed -n 's/^ *"version": "\([^"]*\)",$/\1/p' app/src-tauri/tauri.conf.json | head -1)
[ -n "$version" ] || { echo "package-mac: no version in tauri.conf.json" >&2; exit 1; }
tools/build-app.sh --target universal-apple-darwin "$@"
target=${CARGO_TARGET_DIR:-$root/target}
app="$target/universal-apple-darwin/release/bundle/macos/EV Edit.app"
codesign --verify --deep --strict "$app"
codesign -dv --verbose=2 "$app" 2>&1 | grep -E '^(Authority=Developer ID|TeamIdentifier|Runtime)' || true
mkdir -p "$root/target/dist"
zip="$root/target/dist/EVEdit-$version-mac.zip"
rm -f "$zip"
# ditto keeps the signature, extended attributes and symlinks as Finder's Compress does
ditto -c -k --keepParent "$app" "$zip"
echo "$zip"
