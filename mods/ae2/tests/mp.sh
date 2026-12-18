#!/bin/bash
# Multiplayer tests: one dedicated server and up to two remote clients (docs/multiplayer/mp-spec.md §2).
# EVIDENCE=<dir outside any checkout> tests/mp.sh [tests/mp/NN-*.sh ...]; MP_CLIENTS=1|2, SHOW_WINDOW=1.
set -u
cd "$(dirname "$0")/.." || exit 2
. tests/mp/evidence.sh
mp_require_evidence
. tests/lib/kit.sh
. tests/lib/me.sh
. tests/ae2/lib.sh
. tests/mp/lib.sh
. tests/mp/screens.sh

MP_CLIENTS=${MP_CLIENTS:-2}
case $MP_CLIENTS in 1|2) ;; *) echo "MP_CLIENTS must be 1 or 2"; exit 2;; esac
[ $# -gt 0 ] || set -- tests/mp/[0-9]*.sh
for s in "$@"; do [ -f "$s" ] || { echo "no suite $s"; exit 2; }; done

kit_evidence "mp-$(printf '%s\n' "$@" | sed 's|.*/||; s|\.sh$||' | paste -sd+)"
# A signal also kills kit_evidence's tee, so SIGPIPE must not end the cleanup.
trap '' PIPE
trap 'trap "" INT TERM; mp_shutdown' EXIT
trap 'exit 130' INT TERM
mp_stage
mp_server_start
for n in $(seq 1 "$MP_CLIENTS"); do mp_client_start "$n"; done
mp_world_rules
for s in "$@"; do
  echo "== suite $s"
  mp_suite_begin
  as 1
  # shellcheck disable=SC1090
  . "$s"
  mp_suite_end "$(basename "$s" .sh)"
done
mp_stop
mp_scan_logs
mp_finish
