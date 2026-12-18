# shellcheck shell=bash
# The in-game test kit (see tests/lib/README.md); sourced by tests/ingame.sh only.

KIT_ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
SDK=${SDK:-$HOME/.local/share/sunrise-dev/814d486/sunrise-linux-x86_64}
CTL=${CTL:-$SDK/sunrise-ctl}
RESOURCES=${RESOURCES:-$SDK/.local/sunrise-client/26.3}
GAME_DIR=${GAME_DIR:-$KIT_ROOT/target/ingame/game}
WORLD=${WORLD:-AE2Ingame}
SOCK=${SOCK:-${XDG_RUNTIME_DIR:-${TMPDIR:-/tmp}}/ae2-ingame-$$.sock}
EVIDENCE=${EVIDENCE:-$KIT_ROOT/docs/evidence}
GAMELOG=$GAME_DIR.log
GAME_PID=
pass=0; fail=0; skips=0

# ---- Talking to the game: only ever the socket this run's own kit_launch created.
c(){ "$CTL" --socket "$SOCK" --timeout 90 "$@" </dev/null; }
cmd(){ c command "$*" >/dev/null; }
say(){ c command "$*"; }
w(){ c wait "$1" >/dev/null; }
hand(){ cmd "item replace entity @s hotbar.0 with $1 ${2:-1}"; w 3; c select 1 >/dev/null; }
# The player at (X Y+1 Z+DIST) looking at block X Y Z: in reach to place against, use or open it.
face(){ c tp "$1.5" "$2" "$(($3 + ${4:-2})).5" >/dev/null; w 3; c look-at block "$1" "$2" "$3" >/dev/null; w 2; }

# ---- Asserts: one PASS/FAIL/SKIP line each; kit_finish prints the totals and sets the exit status.
ok(){ pass=$((pass + 1)); echo "PASS $1"; }
no(){ fail=$((fail + 1)); echo "FAIL $1: $(echo "$2" | head -c 400)"; }
skip(){ skips=$((skips + 1)); echo "SKIP $1"; }
check(){ if echo "$2" | grep -q -- "$3"; then ok "$1"; else no "$1" "$2"; fi; }
nocheck(){ if echo "$2" | grep -q -- "$3"; then no "$1" "$2"; else ok "$1"; fi; }
same(){ if [ "$2" = "$3" ]; then ok "$1"; else no "$1" "got [$2], want [$3]"; fi; }
# NAME TRIES TICKS PATTERN COMMAND...: COMMAND's output matches PATTERN within TRIES tries, TICKS apart.
eventually(){
  local name=$1 tries=$2 ticks=$3 pat=$4 out i; shift 4
  for i in $(seq 1 "$tries"); do
    out=$("$@" 2>&1)
    if echo "$out" | grep -q -- "$pat"; then ok "$name"; return 0; fi
    [ "$i" -lt "$tries" ] && w "$ticks"
  done
  no "$name" "$out"; return 1
}
section(){ echo "== $*"; }

# ---- Evidence: the whole run's output in docs/evidence/<name>-<commit>.log, screenshots beside it.
kit_evidence(){ # NAME
  COMMIT=$(git -C "$KIT_ROOT" rev-parse --short HEAD)
  [ -z "$(git -C "$KIT_ROOT" status --porcelain -- src data assets tests Cargo.toml sunrise-mod.toml)" ] || COMMIT="$COMMIT-dirty"
  mkdir -p "$EVIDENCE"
  EVIDENCE_STEM=$EVIDENCE/$1-$COMMIT
  exec > >(tee "$EVIDENCE_STEM.log") 2>&1
  echo "== $1 in game: commit $COMMIT, $(date -u +%Y-%m-%dT%H:%MZ), $(uname -sm), Sunrise $(basename "$(dirname "$SDK")"), world $WORLD"
}
shot(){ c screenshot "$EVIDENCE_STEM-$1.png" >/dev/null && echo "  screenshot $(basename "$EVIDENCE_STEM-$1.png")"; }

# ---- The game, started by the kit in a process group of its own so that shutdown stops all of it.
kit_launch(){ # [GAME ARGS...]
  local args=(--control --offscreen) _ k
  [ "${SHOW_WINDOW:-}" = 1 ] && args=(--control)
  [ -e "$SOCK" ] && { echo "FAIL $SOCK already exists; the kit only drives a game it starts itself"; exit 2; }
  mkdir -p "$GAME_DIR"
  (cd "$KIT_ROOT" && exec setsid cargo sunrise-mod run --resources "$RESOURCES" -- "${args[@]}" --control-socket "$SOCK" \
    --game-dir "$GAME_DIR" --world "$WORLD" --creative --test-terrain --render-distance 4 "$@") > "$GAMELOG" 2>&1 &
  GAME_PID=$!
  for _ in $(seq 1 300); do
    [ -S "$SOCK" ] && c --timeout 5 hello >/dev/null 2>&1 && break
    kill -0 "$GAME_PID" 2>/dev/null || { echo "FAIL the game exited before answering; see $GAMELOG"; tail -20 "$GAMELOG"; exit 1; }
    sleep 2
  done
  c --timeout 300 wait-ready >/dev/null || { echo "FAIL the game did not get ready; see $GAMELOG"; exit 1; }
  for k in "time set day" "gamerule advance_time false" "weather clear" "difficulty peaceful" "gamerule do_tile_drops true"; do cmd "$k"; done
}
kit_shutdown(){
  [ -n "$GAME_PID" ] || return 0
  local _
  c --timeout 30 quit >/dev/null 2>&1
  for _ in $(seq 1 60); do kill -0 "$GAME_PID" 2>/dev/null || break; sleep 1; done
  kill -- -"$GAME_PID" 2>/dev/null
  wait "$GAME_PID" 2>/dev/null
  GAME_PID=
  rm -f "$SOCK"
}
# Save, stop and start again on the same world: for what must survive a restart.
kit_relaunch(){ c save >/dev/null; w 10; kit_shutdown; kit_launch "$@"; }
kit_fresh_world(){ rm -rf "${GAME_DIR:?}/saves/${WORLD:?}"; }
# SECTION KEY VALUE in the game dir's config/ae2/common.json, for the next launch (VALUE is JSON: 5, true, "x").
ae2_config(){
  local f=$GAME_DIR/config/ae2/common.json
  [ -f "$f" ] || { echo "  (no $f yet: launch once first)"; return 1; }
  python3 - "$f" "$@" <<'PY'
import json, sys
path, section, key, value = sys.argv[1:]
with open(path) as fh:
    data = json.load(fh)
data.setdefault(section, {})[key] = json.loads(value)
with open(path, "w") as fh:
    json.dump(data, fh, indent=2)
PY
}

# X0 Z0 X1 Z1 Y: a stone floor at Y-1, air from Y to Y+10, the chunks kept loaded.
pad(){
  cmd "forceload add $1 $2 $3 $4"
  cmd "fill $1 $(($5 - 1)) $2 $3 $(($5 - 1)) $4 minecraft:stone"
  cmd "fill $1 $5 $2 $3 $(($5 + 10)) $4 minecraft:air"
  w 10
}

kit_finish(){
  echo "RESULT pass=$pass fail=$fail skip=$skips"
  if [ -f "$GAMELOG" ]; then
    echo "== the game log's warnings and errors (last 40)"
    grep -iE "warn|error|panicked" "$GAMELOG" | tail -40
  fi
  [ "$fail" -eq 0 ]
}
