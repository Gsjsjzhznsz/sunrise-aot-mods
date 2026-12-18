# shellcheck shell=bash
# Sourced before kit.sh, whose EVIDENCE default is inside the repo.

mp_require_evidence(){
  local dir probe
  [ -n "${EVIDENCE:-}" ] || { echo "set EVIDENCE to a directory outside the checkout"; exit 2; }
  dir=$(realpath -m -- "$EVIDENCE") || exit 2
  probe=$dir
  while [ ! -d "$probe" ]; do probe=$(dirname "$probe"); done
  case $dir/ in "$(pwd -P)"/*) echo "EVIDENCE=$dir is inside the checkout"; exit 2;; esac
  if [ "$(git -C "$probe" rev-parse --is-inside-work-tree --is-inside-git-dir 2>/dev/null | grep -c true)" -gt 0 ]; then
    echo "EVIDENCE=$dir is inside a git checkout"; exit 2
  fi
  EVIDENCE=$dir
}
