#!/bin/bash
# S1 in game: the worker-thread crafting planner and craftingSimulatedExtraction (docs/ae2-base/s1-planner.md section 7).
# Runs only on a local singleplayer game the kit starts: tests/ingame.sh tests/ae2/planner.sh
if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  exec "$(cd "$(dirname "$0")/../.." && pwd)/tests/ingame.sh" "$0"
fi
. "$KIT_ROOT/tests/ae2/lib.sh"

PL_NUGGET=minecraft:iron_nugget
PL_PLANKS=minecraft:oak_planks
PL_BIG=600000

section "planner: fixture (pad, ME network, provider with its patterns, one 1k crafting storage)"
pad 40 -4 56 12 100
c tp 48 101 8 >/dev/null; w 20
me_network 44 100 0
# shellcheck disable=SC2086
me_online "the controller is online" $ME_CONTROLLER
read -r PX PY PZ <<< "$ME_PORT"
cmd "setblock $ME_PORT ae2:pattern_provider"
cmd "setblock $((PX + 1)) $PY $PZ ae2:1k_crafting_storage"
w 10
me_online "the pattern provider is on the network" "$PX" "$PY" "$PZ"
me_online "the crafting storage is on the network" "$((PX + 1))" "$PY" "$PZ"
put_pattern "$ME_PORT" 0 "1*minecraft:bucket 1*minecraft:iron_ingot" "1*$PL_NUGGET 1*minecraft:bucket"
put_pattern "$ME_PORT" 1 "1*minecraft:oak_log" "4*$PL_PLANKS"
# The provider hands new patterns to the planner on its next scan, so the first plans may still miss them.
probe(){ plan_begin "$PX" "$PY" "$PZ" "$PL_NUGGET" 1 >/dev/null; plan_wait "$PX" "$PY" "$PZ" 100; }
eventually "the chain pattern is known to the planner" 20 10 "missing=.*minecraft:iron_ingot|0|0|:1" probe
probe2(){ plan_begin "$PX" "$PY" "$PZ" "$PL_PLANKS" 4 >/dev/null; plan_wait "$PX" "$PY" "$PZ" 100; }
eventually "the planks pattern is known to the planner" 20 10 "missing=.*minecraft:oak_log|0|0|:1" probe2
same "no calculation is left in flight" "$(ae2say ae2debug plans)" ""

section "planner 7.1: craftingCalculationTimePerTick spreads a huge plan over ticks"
same "the config starts at 5 ms" "$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["craftingCPU"]["craftingCalculationTimePerTick"])' "$GAME_DIR/config/ae2/common.json")" 5
check "beginning answers calculating (the server did not block)" "$(plan_begin "$PX" "$PY" "$PZ" "$PL_NUGGET" "$PL_BIG")" "^calculating$"
w 1
one=$(ae2say ae2debug plans)
check "plans lists the calculation, Waiting or Running" "$one" "phase=\(Waiting\|Running\)"
s1=$(echo "$one" | sed -n 's/.*steps=\([0-9]*\).*/\1/p')
w 10
two=$(ae2say ae2debug plans)
s2=$(echo "$two" | sed -n 's/.*steps=\([0-9]*\).*/\1/p')
echo "  steps after 1 tick: ${s1:-?}, after 11 ticks: ${s2:-?}"
if [ -n "$s1" ] && [ -n "$s2" ] && [ "$s2" -gt "$s1" ]; then ok "steps keep growing across ticks"; else no "steps keep growing across ticks" "$one / $two"; fi
check "the poll still answers calculating: the plan is not done in one call" "$(plan_poll "$PX" "$PY" "$PZ")" "^calculating"
res=$(plan_wait "$PX" "$PY" "$PZ" 600)
echo "  default 5 ms: $res"
T5=${res%% *}
check "the plan is ready, with the missing ingredients" "$res" "ready amount=$PL_BIG .*simulation=1 .*missing=minecraft:bucket|0|0|:1,minecraft:iron_ingot|0|0|:$PL_BIG"
check "the plan needs 2400024 bytes (the cap is the planner's, not the old 1,000,000 steps)" "$res" "bytes=2400024"
same "a finished calculation leaves nothing in flight" "$(ae2say ae2debug plans)" ""

section "planner 7.1: cancelling"
plan_begin "$PX" "$PY" "$PZ" "$PL_NUGGET" "$PL_BIG" >/dev/null
w 3
same "cancel answers cancelled" "$(ae2say ae2debug plan "$PX" "$PY" "$PZ" cancel)" "cancelled"
w 2
same "within 2 ticks plans lists nothing" "$(ae2say ae2debug plans)" ""
same "and the poll answers none" "$(plan_poll "$PX" "$PY" "$PZ")" "none"
same "cancelling again finds nothing" "$(ae2say ae2debug plan "$PX" "$PY" "$PZ" cancel)" "none"

section "planner 7.2: craftingSimulatedExtraction with an insert-only storage bus that shows all"
# A part used on a cable lands on the clicked side; a storage bus beside the cable at the port's row.
hand ae2:storage_bus
c tp "$((PX + 3)).5" "$PY" "$((PZ - 1)).5" >/dev/null; w 3
c look-at block "$PX" "$PY" "$((PZ - 1))" >/dev/null; w 3
c interact "$PX" "$PY" "$((PZ - 1))" >/dev/null; w 5
BUS="$((PX + 1)) $PY $((PZ - 1))"
CHEST="$((PX + 2)) $PY $((PZ - 1))"
check "the storage bus was placed on the cable's east side" "$(c block $BUS)" "ae2:storage_bus"
cmd "setblock $CHEST minecraft:chest"
cmd "item replace block $CHEST container.0 with minecraft:oak_log 4"
w 5
# shellcheck disable=SC2086
c interact $BUS >/dev/null; w 5
check "the storage bus screen is open" "$(c screen)" "ME Storage Bus"
# The toolbar sits left of the screen, 16 px buttons 20 px apart from y 8 of the menu: report is the third, access the fifth.
c click-at 168 80 >/dev/null; w 3
c click-at 168 120 >/dev/null; w 3
c click-at 168 120 >/dev/null; w 3
shot storage-bus-insert-only-show-all
c close >/dev/null; w 3
cmd "item replace entity @s hotbar.0 with minecraft:air"
# shellcheck disable=SC2086
me_online "the storage bus is on the network" $BUS

sx() { # the plan of 16 planks at the default setting, printed as one line
  plan_begin "$PX" "$PY" "$PZ" "$PL_PLANKS" 16 >/dev/null
  plan_wait "$PX" "$PY" "$PZ" 200
}
set_extraction(){ ae2_config craftingCPU craftingSimulatedExtraction "$1" && ae2say ae2 reloadconfig >/dev/null; w 5; }
eventually "default false: the plan counts the 4 logs the bus lists (simulation=0)" 20 10 "simulation=0 used=minecraft:oak_log|0|0|:4" sx
check "starting it fails on the missing logs" "$(ae2say ae2debug plan "$PX" "$PY" "$PZ" start)" "^error missing 4 minecraft:oak_log"
same "the chest still holds its 4 logs" "$(c container $CHEST | python3 -c 'import json,sys; print(sum(s["count"] for s in json.load(sys.stdin)["slots"] if s))')" 4
set_extraction true
check "true: the bus's logs cannot be extracted, so the plan is partial" "$(sx)" "simulation=1 used= missing=minecraft:oak_log|0|0|:4"
set_extraction false
check "back to false: the first answer returns" "$(sx)" "simulation=0 used=minecraft:oak_log|0|0|:4"

section "planner: a small plan starts a job on the one-block CPU"
put_pattern "$ME_PORT" 2 "1*minecraft:birch_log" "4*minecraft:birch_planks"
me_insert minecraft:birch_log 4 || no "4 birch logs went into storage" "$(me_iface_items)"
small(){ plan_begin "$PX" "$PY" "$PZ" minecraft:birch_planks 16 >/dev/null; plan_wait "$PX" "$PY" "$PZ" 200; }
eventually "16 birch planks from the 4 logs in storage is a complete plan" 20 10 "ready amount=16 .*simulation=0 used=minecraft:birch_log|0|0|:4 missing=$" small
check "starting it takes the one-block CPU" "$(ae2say ae2debug plan "$PX" "$PY" "$PZ" start)" "^started "
cmd "setblock $((PX + 1)) $PY $PZ minecraft:air"
w 5

section "planner 7.1: craftingCalculationTimePerTick governs the pace"
set_time(){ ae2_config craftingCPU craftingCalculationTimePerTick "$1" && ae2say ae2 reloadconfig >/dev/null; w 5; }
timed(){ plan_begin "$PX" "$PY" "$PZ" "$PL_NUGGET" "$PL_BIG" >/dev/null; plan_wait "$PX" "$PY" "$PZ" 3000; }
set_time 1;  r1=$(timed);  echo "  1 ms: $r1"
set_time 20; r20=$(timed); echo "  20 ms: $r20"
set_time 5
T1=${r1%% *}; T20=${r20%% *}
echo "  ticks to ready: 1 ms $T1, 5 ms $T5, 20 ms $T20"
check "1 ms still finishes the same plan" "$r1" "ready amount=$PL_BIG .*simulation=1"
check "20 ms still finishes the same plan" "$r20" "ready amount=$PL_BIG .*simulation=1"
if [ "$T1" -gt "$T20" ]; then ok "1 ms takes more ticks than 20 ms ($T1 > $T20)"; else no "1 ms takes more ticks than 20 ms" "$T1 vs $T20"; fi
if [ "$T1" -gt "$T5" ] && [ "$T5" -ge "$T20" ]; then ok "1 ms > 5 ms >= 20 ms ($T1 > $T5 >= $T20)"; else no "the budget orders the pace" "$T1 $T5 $T20"; fi

section "planner 7.1: AE2's own tick time stays small while a plan runs (evidence)"
set_time 20
before=$(grep -ac "tick monitor" "$GAMELOG")
ae2say ae2 tickmonitor true >/dev/null
w 45
plan_begin "$PX" "$PY" "$PZ" "$PL_NUGGET" "$PL_BIG" >/dev/null
w 45
ae2say ae2debug plan "$PX" "$PY" "$PZ" cancel >/dev/null
ae2say ae2 tickmonitor false >/dev/null
w 5
lines=$(grep -a "tick monitor" "$GAMELOG" | tail -n +$((before + 1)))
echo "$lines" | sed 's/^/  /'
if [ "$(echo "$lines" | grep -c .)" -ge 2 ]; then ok "the tick monitor logged lines before and during the plan"; else no "the tick monitor logged lines" "$lines"; fi
worst=$(echo "$lines" | sed -n 's/.*(\([0-9.]*\) ms each).*/\1/p' | sort -g | tail -1)
echo "  worst AE2 time per level tick: ${worst:-?} ms (the plan's slice is 20 ms and not spent on the server thread)"
if python3 -c 'import sys; sys.exit(0 if float(sys.argv[1]) < 20 else 1)' "${worst:-99}"; then ok "AE2's time per tick stays below the 20 ms slice"; else no "AE2's time per tick" "$worst ms"; fi
set_time 5

section "planner 7.1: a calculation in flight does not stop the game from stopping"
plan_begin "$PX" "$PY" "$PZ" "$PL_NUGGET" "$PL_BIG" >/dev/null
w 5
check "a calculation is in flight" "$(ae2say ae2debug plans)" "phase="
kit_relaunch
c tp 48 101 8 >/dev/null; w 40
same "after the relaunch no calculation is left" "$(ae2say ae2debug plans)" ""
# shellcheck disable=SC2086
me_online "after the relaunch the provider is online again" "$PX" "$PY" "$PZ"
eventually "after the relaunch the planner answers again" 20 10 "missing=.*minecraft:iron_ingot|0|0|:1" probe
