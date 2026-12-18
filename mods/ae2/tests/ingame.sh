#!/bin/bash
# In-game tests on a local game this script starts and stops itself; usage and suites in tests/lib/README.md.
set -u
cd "$(dirname "$0")/.." || exit 2
. tests/lib/kit.sh
. tests/lib/me.sh

[ $# -gt 0 ] || set -- kit
SUITES=()
for s in "$@"; do
  if [ "$s" = kit ]; then SUITES+=(tests/lib/selftest.sh)
  elif [ -f "$s" ]; then SUITES+=("$s")
  elif [ -d "tests/addons/$s" ]; then
    found=$(find "tests/addons/$s" -maxdepth 1 -name '*.sh' | sort)
    [ -n "$found" ] || { echo "no tests/addons/$s/*.sh"; exit 2; }
    while read -r f; do SUITES+=("$f"); done <<< "$found"
  else echo "unknown suite $s: kit, an addon id under tests/addons/, or a script"; exit 2
  fi
done

NAME=${EVIDENCE_NAME:-ingame-$(printf '%s\n' "$@" | sed 's|.*/||; s|\.sh$||' | paste -sd+)}
kit_evidence "$NAME"
trap kit_shutdown EXIT
kit_fresh_world
kit_launch
for s in "${SUITES[@]}"; do
  echo "== suite $s"
  # shellcheck disable=SC1090
  . "$s"
done
kit_shutdown
kit_finish
