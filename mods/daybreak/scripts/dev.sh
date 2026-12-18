#!/usr/bin/env bash
# Build (and optionally run) Daybreak with the portable toolchain.
set -euo pipefail
export PATH="$HOME/.cache/daybreak/bin:$HOME/.local/share/sunrise/launcher/rust/1.99.1-x86_64-unknown-linux-gnu/bin:$PATH"
cd "$(dirname "$0")/.."
VERSION_DIR="$HOME/.local/share/sunrise/launcher/versions/nightly-2026-11-20-9425651"
case "${1:-build}" in
  build) cargo-sunrise-mod sunrise-mod build ;;
  test) shift; cargo test "$@" ;;
  check) cargo-sunrise-mod sunrise-mod check ;;
  # Wayland cannot hide a window, so --offscreen only works through X11.
  run) shift; [[ " $* " == *" --offscreen "* ]] && unset WAYLAND_DISPLAY; exec cargo-sunrise-mod sunrise-mod run --resources "$(dirname "$(find "$VERSION_DIR/.local" -maxdepth 4 -name sunrise-resources.json | head -1)")" -- "$@" ;;
  ctl) shift; exec "$VERSION_DIR/sunrise-ctl" --socket "${DAYBREAK_SOCKET:-$XDG_RUNTIME_DIR/daybreak-dev.sock}" "$@" ;;
  *) echo "usage: scripts/dev.sh build|check|test|run [game args]|ctl [command]" >&2; exit 2 ;;
esac