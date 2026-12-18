# shellcheck shell=bash disable=SC2034
# The multiplayer layer over tests/lib/kit.sh and me.sh: `as N` picks the player every kit function drives.

MP_DIR=$KIT_ROOT/target/mp
MP_APP=$MP_DIR/app
MP_SERVER_DIR=$MP_DIR/server
MP_SERVER_LOG=$MP_DIR/server.log
MP_FIFO=$MP_DIR/server.in
MP_PORT=
MP_SERVER_PID=
MP_PLAYER=1
declare -A MP_CLIENT_PID=() MP_SOCK=()
MP_LOG_MARK=0
MP_SERVER_RUN=0
MP_SUITE_LOGS=()
MP_BAD="panicked|a mod's payload handler failed|payload [a-z0-9_.-]+:[a-z0-9_./-]+ failed|failed on raw channel"

mp_die(){ echo "FAIL $*"; exit 1; }
mp_client_log(){ echo "$MP_DIR/client$1.log"; }

# FILE PID PATTERN SECONDS: blocks until FILE has a line matching PATTERN; fails when PID exits or SECONDS pass.
mp_wait_log(){
  local fd tail_pid rc
  exec {fd}< <(exec timeout "$4" tail -n +1 -f --pid="$2" "$1")
  tail_pid=$!
  grep -qm1 -- "$3" <&"$fd"; rc=$?
  kill "$tail_pid" 2>/dev/null
  exec {fd}<&-
  return "$rc"
}
# PID SECONDS: blocks until PID exits; fails after SECONDS.
mp_wait_exit(){ timeout "$2" tail --pid="$1" -f /dev/null; }

mp_env(){ # HOME_NAME COMMAND...: replaces the calling subshell, so its PID leads the process group
  local home=$MP_DIR/sunrise/$1; shift
  exec env SUNRISE_HOME="$home" SUNRISE_LAUNCHER_HOME="$home/launcher" SUNRISE_LAUNCHER_NO_SELF_UPDATE=1 \
    SUNRISE_NO_AUDIO=1 LD_LIBRARY_PATH="$MP_APP" "$@"
}

# One build; the server and every client run from one copy of the staged app.
mp_stage(){
  local exe run=$KIT_ROOT/target/sunrise-mod/run
  rm -rf "$MP_DIR"; mkdir -p "$MP_DIR"
  cargo sunrise-mod build > "$MP_DIR/build.log" 2>&1 || { tail -20 "$MP_DIR/build.log"; mp_die "cargo sunrise-mod build"; }
  [ -f target/sunrise-mod/ae2.smod ] || mp_die "no target/sunrise-mod/ae2.smod"
  # The client-target program: a --dedicated stage lacks the built-in libraries (jei, geckolib) ae2 is built against.
  cargo sunrise-mod run --resources "$RESOURCES" -- --launch-api > "$MP_DIR/stage.log" 2>&1 \
    || { tail -20 "$MP_DIR/stage.log"; mp_die "staging the game"; }
  exe=$(sed -n 's/^Starting \(.*\) with .*/\1/p' "$MP_DIR/stage.log" | head -1)
  [ -n "$exe" ] || mp_die "the stage run did not name the program it starts"
  cp -a "$run/app" "$MP_APP"
  MP_EXE=$MP_APP/$(basename "$exe")
  grep -q '"mod":"ae2"' "$MP_APP/native-mods.json" || mp_die "the staged app has no ae2 mod"
  echo "  staged $(basename "$MP_EXE") with ae2.smod's build ($(stat -c %s target/sunrise-mod/ae2.smod) bytes)"
}

mp_server_start(){
  mkdir -p "$MP_SERVER_DIR"
  MP_SERVER_RUN=$((MP_SERVER_RUN + 1))
  [ "$MP_SERVER_RUN" -eq 1 ] || MP_SERVER_LOG=$MP_DIR/server$MP_SERVER_RUN.log
  MP_PORT=$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
  echo "eula=true" > "$MP_SERVER_DIR/eula.txt"
  python3 - "$MP_SERVER_DIR/ops.json" <<'PY'
import hashlib, json, sys, uuid
def offline(name):
    d = bytearray(hashlib.md5(("OfflinePlayer:" + name).encode()).digest())
    d[6] = d[6] & 0x0F | 0x30
    d[8] = d[8] & 0x3F | 0x80
    return str(uuid.UUID(bytes=bytes(d)))
with open(sys.argv[1], "w") as f:
    json.dump([{"uuid": offline(n), "name": n, "level": 4, "bypassesPlayerLimit": False} for n in ("mp1", "mp2")], f)
PY
  cat > "$MP_SERVER_DIR/server.properties" <<EOF
online-mode=false
enforce-secure-profile=false
server-ip=127.0.0.1
server-port=$MP_PORT
spawn-protection=0
gamemode=creative
difficulty=peaceful
level-type=minecraft\:flat
generate-structures=false
view-distance=4
simulation-distance=4
EOF
  # The mod's debug log (ae2-debug.log in the server folder) records each menu button's dimension.
  : > "$MP_SERVER_DIR/ae2-debug"
  mkfifo "$MP_FIFO"
  exec 9<>"$MP_FIFO"
  (cd "$MP_SERVER_DIR" && mp_env server setsid "$MP_EXE" --game-dir "$MP_SERVER_DIR" --resources "$RESOURCES" \
    --dedicated --nogui --port "$MP_PORT") < "$MP_FIFO" > "$MP_SERVER_LOG" 2>&1 9>&- &
  MP_SERVER_PID=$!
  mp_wait_log "$MP_SERVER_LOG" "$MP_SERVER_PID" 'Done (' 300 || { tail -20 "$MP_SERVER_LOG"; mp_die "the server did not start"; }
  echo "  server ready on 127.0.0.1:$MP_PORT"
}
mp_console(){ printf '%s\n' "$*" >&9; }

mp_client_start(){ # N
  local n=$1 args=(--control --offscreen) sock log
  [ "${SHOW_WINDOW:-}" = 1 ] && args=(--control)
  sock=${XDG_RUNTIME_DIR:-${TMPDIR:-/tmp}}/ae2-mp-$$-$n.sock
  log=$(mp_client_log "$n")
  [ -e "$sock" ] && mp_die "$sock already exists; the harness only drives a game it starts itself"
  mkdir -p "$MP_DIR/client$n"
  (cd "$MP_DIR/client$n" && mp_env "client$n" setsid "$MP_EXE" --resources "$RESOURCES" "${args[@]}" \
    --control-socket "$sock" --game-dir "$MP_DIR/client$n" --name "mp$n" --server "127.0.0.1:$MP_PORT" \
    --render-distance 4) > "$log" 2>&1 9>&- &
  MP_CLIENT_PID[$n]=$!
  MP_SOCK[$n]=$sock
  mp_wait_log "$log" "${MP_CLIENT_PID[$n]}" "control socket $sock" 300 || { tail -20 "$log"; mp_die "client mp$n did not open its socket"; }
  as "$n"
  c --timeout 300 wait-ready 280 >/dev/null || { tail -20 "$log"; mp_die "client mp$n did not join"; }
  c options-set tutorialStep none >/dev/null
  echo "  client mp$n joined"
}
as(){ MP_PLAYER=$1; SOCK=${MP_SOCK[$1]}; }

mp_world_rules(){
  local k
  as 1
  for k in "gamerule log_admin_commands false" "time set day" "gamerule advance_time false" "weather clear" "gamerule do_tile_drops true" "gamerule spawn_mobs false"; do cmd "$k"; done
}

# ---- A joined server answers commands in the chat only, so the kit's primitives that assume a local world are replaced.
say(){
  local mark since
  mark="mpdone$(date +%s%N)"
  since=$(c events --limit 1 | python3 -c 'import json, sys; print(json.load(sys.stdin)["last"])')
  c command "$*" >/dev/null
  c command "tellraw @s \"$mark\"" >/dev/null
  c wait-for chat "$mark" --since "$since" --timeout 30 >/dev/null || echo "  (no reply to: $*)" >&2
  c events --since "$since" | python3 -c '
import json, sys
lines = []
for e in json.load(sys.stdin)["events"]:
    if e.get("event") != "chat":
        continue
    if sys.argv[1] in e["text"]:
        break
    lines.append(e["text"])
print(json.dumps({"chat": lines}))' "$mark"
}
cmd(){ say "$*" >/dev/null; }
reply(){ say "$*" | python3 -c 'import json, sys; print("\n".join(json.load(sys.stdin)["chat"]))'; }
# X Y Z: the server moves the player (`c tp` only moves a client's own copy).
goto(){ cmd "tp @s $1 $2 $3"; c --timeout 120 wait-ready >/dev/null; w 5; }
face(){ goto "$1.5" "$2" "$(($3 + ${4:-2})).5"; c look-at block "$1" "$2" "$3" >/dev/null; w 2; }
dimension(){ c state | python3 -c 'import json, sys; print(json.load(sys.stdin)["dimension"])'; }
# The client's copy of a modded container is not the server's, so the interface is read and filled by commands.
me_iface_items(){
  # shellcheck disable=SC2086
  reply "data get block $ME_IFACE Items" | python3 -c '
import re, sys
text = sys.stdin.read()
out = []
for entry in re.findall(r"\{[^{}]*Slot: [0-8]b[^{}]*\}", text):
    item, count = re.search(r"id: \"([^\"]+)\"", entry), re.search(r"count: (\d+)", entry)
    out.append("%sx%s" % (item.group(1), count.group(1) if count else 1))
print(" ".join(out))'
}
me_insert(){
  cmd "item replace block $ME_IFACE container.0 with $1 $2"
  local _
  for _ in $(seq 1 10); do w 10; [ "$(me_iface_items)" = "" ] && return 0; done
  echo "  me_insert: the interface still holds $(me_iface_items)"; return 1
}
shot(){ c screenshot "$EVIDENCE_STEM-p$MP_PLAYER-$1.png" >/dev/null && echo "  screenshot $(basename "$EVIDENCE_STEM-p$MP_PLAYER-$1.png")"; }

# N: leaves the server but keeps the client program, so its own state survives into the next join.
mp_leave(){ as "$1"; c disconnect >/dev/null; }
mp_join(){ as "$1"; c connect "127.0.0.1:$MP_PORT" >/dev/null; c --timeout 300 wait-ready 280 >/dev/null || mp_die "mp$1 did not rejoin"; }
# Everyone leaves, the server saves and stops, and a new server process loads the same world.
mp_server_restart(){
  local n
  for n in "${!MP_SOCK[@]}"; do mp_leave "$n"; done
  mp_console "save-all flush"
  mp_server_quit
  same "the server stopped cleanly before the restart" "$MP_SERVER_CLEAN" yes
  mp_server_start
  MP_SUITE_LOGS+=("$MP_SERVER_LOG")
  for n in "${!MP_SOCK[@]}"; do mp_join "$n"; done
  as 1
}

mp_suite_begin(){ MP_LOG_MARK=$(wc -l < "$MP_SERVER_LOG"); MP_SUITE_LOGS=("$MP_SERVER_LOG"); }
mp_suite_end(){ # NAME
  local n bad
  for n in "${!MP_SOCK[@]}"; do
    as "$n"
    check "$1: mp$n is still in the world" "$(dimension 2>&1)" "^minecraft:"
  done
  bad=$({ tail -n +"$((MP_LOG_MARK + 1))" "${MP_SUITE_LOGS[0]}"; for n in "${MP_SUITE_LOGS[@]:1}"; do cat "$n"; done; } |
    grep -E "WARN|ERROR" | grep -E "ae2|merequester|extendedae|advanced_ae")
  same "$1: the server logged no WARN or ERROR naming the mod" "$bad" ""
}

mp_client_quit(){ # N
  local n=$1 pid=${MP_CLIENT_PID[$1]:-}
  [ -n "$pid" ] || return 0
  as "$n"
  c --timeout 15 disconnect >/dev/null 2>&1
  c --timeout 15 quit >/dev/null 2>&1
  mp_wait_exit "$pid" 60 || echo "  mp$n did not quit in 60 s; killing its process group"
  kill -KILL -- -"$pid" 2>/dev/null
  wait "$pid" 2>/dev/null
  rm -f "${MP_SOCK[$n]}"
  unset "MP_CLIENT_PID[$n]" "MP_SOCK[$n]"
}
mp_server_quit(){
  [ -n "$MP_SERVER_PID" ] || return 0
  MP_SERVER_CLEAN=yes
  mp_console stop
  mp_wait_exit "$MP_SERVER_PID" 90 || MP_SERVER_CLEAN="did not exit within 90 s of stop"
  kill -KILL -- -"$MP_SERVER_PID" 2>/dev/null
  wait "$MP_SERVER_PID"; local rc=$?
  [ "$MP_SERVER_CLEAN" != yes ] || [ "$rc" -eq 0 ] || MP_SERVER_CLEAN="exit status $rc"
  MP_SERVER_PID=
  exec 9>&-
  rm -f "$MP_FIFO"
}
mp_shutdown(){
  local n
  for n in "${!MP_CLIENT_PID[@]}"; do mp_client_quit "$n"; done
  mp_server_quit
}
# The asserted shutdown of a run that reached its end.
mp_stop(){
  section "MP-0: clean shutdown"
  local groups="$MP_SERVER_PID ${MP_CLIENT_PID[*]}" g left=
  mp_shutdown
  same "the server stopped cleanly on the console's stop" "$MP_SERVER_CLEAN" yes
  for g in $groups; do pgrep -g "$g" >/dev/null && left="$left $g"; done
  same "no process of the run is left" "$left" ""
}
mp_scan_logs(){
  section "logs: no panic, no payload-handler failure and no kick"
  local f name n=0
  for f in "$MP_DIR"/server*.log "$MP_DIR"/client[0-9].log "$MP_DIR"/sunrise/client[0-9]/logs/latest.log; do
    name=$(realpath --relative-to="$MP_DIR" "$f" | tr / -)
    [ -s "$f" ] || { no "$name was written" "$f is missing or empty"; continue; }
    cp "$f" "$EVIDENCE_STEM-$name"
    same "$name is clean" "$(grep -E "$MP_BAD" "$f" | head -3)" ""
  done
  same "the server dropped no player" "$(grep -h -E "lost connection: " "$MP_DIR"/server*.log | grep -vE "lost connection: Disconnected$")" ""
  [ ! -f "$MP_SERVER_DIR/ae2-debug.log" ] || cp "$MP_SERVER_DIR/ae2-debug.log" "$EVIDENCE_STEM-ae2-debug.log"
}
mp_finish(){
  # shellcheck disable=SC2154
  echo "RESULT pass=$pass fail=$fail skip=$skips"
  echo "== the server log's warnings and errors (last 20)"
  grep -h -E "WARN|ERROR|panicked" "$MP_DIR"/server*.log | tail -20
  [ "$fail" -eq 0 ]
}
