#!/usr/bin/env bash
# Wraps the UI you just built into a local OpenRB-F38.app for everyday runs (task-110), so the
# Dock and Activity Monitor show the app icon (an unbundled binary has none), without building
# the .dmg:
#
#   cargo build --release -p orb-ui && scripts/macos-dev-app.sh && open target/OpenRB-F38.app
#
#   scripts/macos-dev-app.sh [UI_BINARY]
#
# UI_BINARY defaults to target/release/OpenRB-F38. The app is target/OpenRB-F38.app (a copy of
# the binary, ad-hoc signed; run the script again after each build). To pass arguments or see
# the output, run the binary inside: target/OpenRB-F38.app/Contents/MacOS/OpenRB-F38 SONG.rbs
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
ui=${1:-${CARGO_TARGET_DIR:-$root/target}/release/OpenRB-F38}
[ -f "$ui" ] || { echo "no $ui: cargo build --release -p orb-ui" >&2; exit 1; }
exec "$root/scripts/macos-app.sh" "${CARGO_TARGET_DIR:-$root/target}" "$ui"
