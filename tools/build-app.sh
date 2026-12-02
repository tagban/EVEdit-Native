#!/bin/sh
# Builds EV Edit's window as an .app. On a Mac it signs the app with the keychain's Developer ID
# Application identity (or $APPLE_SIGNING_IDENTITY), so macOS keeps what you allowed it (files on
# other volumes, say) from one build to the next. Unsigned, or signed ad hoc, each build is a
# new app to macOS and it asks again.
#
#   tools/build-app.sh            release:  target/release/bundle/macos/EV Edit.app
#   tools/build-app.sh --debug    debug:    target/debug/bundle/macos/EV Edit.app
#
# Other arguments go to `cargo tauri build`. Set CARGO_TARGET_DIR to build somewhere else.
set -eu
cd "$(dirname "$0")/../app/src-tauri"
if [ "$(uname)" = Darwin ]; then
    if [ -z "${APPLE_SIGNING_IDENTITY:-}" ]; then
        # The identity's hash, so no name is needed here.
        APPLE_SIGNING_IDENTITY=$(security find-identity -v -p codesigning |
            awk '/"Developer ID Application: / { print $2; exit }')
    fi
    if [ -n "$APPLE_SIGNING_IDENTITY" ]; then
        export APPLE_SIGNING_IDENTITY
    else
        echo "build-app: no Developer ID Application identity in the keychain, so the app is" >&2
        echo "build-app: signed ad hoc and macOS will ask for permissions again after each build" >&2
    fi
fi
exec cargo tauri build --bundles app "$@"
