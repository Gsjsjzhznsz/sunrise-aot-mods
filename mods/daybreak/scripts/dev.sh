#!/usr/bin/env bash
# Build, test or run Daybreak with the Sunrise launcher's own Rust.
set -euo pipefail
RUST="$HOME/.local/share/sunrise/launcher/rust/1.99.1-x86_64-unknown-linux-gnu/bin"
TOOLS="$HOME/.cache/daybreak"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION_DIR="$HOME/.local/share/sunrise/launcher/versions/dev-2026-12-02-814d486"
export PATH="$TOOLS/bin:$RUST:$PATH"
cd "$ROOT"
case "${1:-build}" in
  build) cargo-sunrise-mod sunrise-mod build ;;
  check) shift; cargo-sunrise-mod sunrise-mod check "$@" ;;
  test) shift; cargo test "$@" ;;
  run)
    shift
    # Wayland cannot hide a window, so --offscreen only works through X11.
    [[ " $* " == *" --offscreen "* ]] && unset WAYLAND_DISPLAY
    RES="$(dirname "$(find "$VERSION_DIR/.local" -maxdepth 4 -name sunrise-resources.json | head -1)")"
    exec "$TOOLS/814d486/cargo-sunrise-mod" sunrise-mod run --resources "$RES" -- "$@" ;;
  ctl) shift; exec "$VERSION_DIR/sunrise-ctl" --socket "${DAYBREAK_SOCKET:-$XDG_RUNTIME_DIR/daybreak-dev.sock}" "$@" ;;
  *) echo "usage: scripts/dev.sh build|check|test|run [game args]|ctl [command]" >&2; exit 2 ;;
esac