#!/bin/bash
# AE2 base network, power, bus and quantum bridge behaviours in game. tests/ingame.sh tests/ae2/net_power.sh
if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  exec "$(cd "$(dirname "$0")/../.." && pwd)/tests/ingame.sh" "$0"
fi
. "$KIT_ROOT/tests/ae2/lib.sh"

blockstate(){ c block "$@" | python3 -c 'import json, sys; print(json.load(sys.stdin)["state"])'; }
prop(){ blockstate "$2" "$3" "$4" | grep -o "[[,]$1=[a-z0-9_]*" | cut -d= -f2; }
bdata(){ ae2say data get block "$@"; }
# X Y Z: a store's internalCurrentPower, 0 when it has none.
stored(){ bdata "$@" | python3 -c 'import re, sys; m = re.search(r"internalCurrentPower: ([0-9.E]+)d", sys.stdin.read()); print(float(m.group(1)) if m else 0.0)'; }
comparator_out(){ bdata "$@" | python3 -c 'import re, sys; m = re.search(r"OutputSignal: (\d+)", sys.stdin.read()); print(m.group(1) if m else 0)'; }
# MIN COMMAND...: "yes N" once COMMAND's number is at least MIN.
atleast(){ local min=$1 v; shift; v=$("$@"); python3 -c 'import sys; v, m = float(sys.argv[1]), float(sys.argv[2]); print(("yes" if v >= m else "no"), v)' "$v" "$min"; }
gridof(){ me_node "$@" | grep -o 'grid=[0-9]*'; }
# X Y Z SIDE=part ...: a cable bus holding a fluix glass cable and those parts (sides 0 down, 1 up, 2 north, 3 south, 4 west, 5 east).
bus_cell(){
  local at="$1 $2 $3" nbt='cable:"ae2:fluix_glass_cable"' p; shift 3
  for p in "$@"; do nbt="$nbt,p${p%%=*}:{id:\"${p#*=}\"}"; done
  cmd "setblock $at minecraft:air"; cmd "setblock $at ae2:cable_bus{$nbt}"
}
channelmode(){ ae2say ae2 channelmode "$1" >/dev/null; w 40; }
# NAME EX EY EZ TX TY TZ: a screenshot from E towards T, with no HUD.
view(){
  cmd "item replace entity @s hotbar.0 with minecraft:air"; cmd "gamemode spectator"
  c tp "$2" "$3" "$4" >/dev/null; w 10; c look-at "$5" "$6" "$7" >/dev/null
  c key f1 tap >/dev/null; w 20; shot "$1"; c key f1 tap >/dev/null
  cmd "gamemode creative"; w 3
}

# ---------------------------------------------------------------- 1 channel modes
section "row 1: channel modes change how many devices a smart cable and an ad hoc network run"
pad 296 -6 316 26 100
c tp 305 104 8 >/dev/null; w 20
# Z: a smart cable run 302..307 with 11 interfaces, none touching the block at 301.
channel_run(){
  local z=$1 x
  IFACES=()
  for x in 302 303 304 305 306 307; do cmd "setblock $x 100 $z ae2:fluix_smart_cable"; done
  for x in 303 304 305 306 307; do
    cmd "setblock $x 100 $((z - 1)) ae2:interface"; cmd "setblock $x 100 $((z + 1)) ae2:interface"
    IFACES+=("$x 100 $((z - 1))" "$x 100 $((z + 1))")
  done
  cmd "setblock 308 100 $z ae2:interface"; IFACES+=("308 100 $z")
}
# shellcheck disable=SC2086
active_count(){ local p; for p in "${IFACES[@]}"; do me_node $p; done | grep -c "active=true"; }

channel_run 0
cmd "setblock 301 100 0 ae2:controller"; cmd "setblock 300 100 0 ae2:creative_energy_cell"; w 60
CTRL=("${IFACES[@]}")
channel_run 10
cmd "setblock 301 100 10 ae2:creative_energy_cell"; w 60
ADHOC=("${IFACES[@]}")
check "the mode starts at default" "$(ae2say ae2 channelmode)" "default"
for step in "default 8 true 0" "x2 11 false 11" "infinite 11 false 11" "default 8 true 0"; do
  read -r mode ctrl_want many adhoc_want <<< "$step"
  channelmode "$mode"
  IFACES=("${CTRL[@]}")
  eventually "$mode, controller: $ctrl_want of 11 interfaces have a channel" 10 10 "^$ctrl_want\$" active_count
  check "$mode, controller: the first smart cable carries $ctrl_want channels" "$(me_node 302 100 0)" " channels=$ctrl_want "
  IFACES=("${ADHOC[@]}")
  eventually "$mode, no controller: $adhoc_want of 11 interfaces are active" 10 10 "^$adhoc_want\$" active_count
  check "$mode, no controller: too_many=$many" "$(me_node 302 100 10)" "too_many=$many "
done
view channel-runs 305 108 20 305 100 5
check "the mode is back to default" "$(ae2say ae2 channelmode)" "default"
ae2_config general channels '"x2"'; ae2say ae2 reloadconfig >/dev/null; w 40
IFACES=("${CTRL[@]}")
eventually "the channels option x2 in common.json, reloaded: 11 of 11 interfaces have a channel" 10 10 "^11\$" active_count
ae2_config general channels '"default"'; ae2say ae2 reloadconfig >/dev/null; w 40
eventually "the channels option back to default, reloaded: 8 of 11" 10 10 "^8\$" active_count

# ---------------------------------------------------------------- 2 energy cells
section "row 2: energy cells and dense energy cells store AE, change their look and drive a comparator"
pad 326 -4 356 16 100
c tp 340 104 12 >/dev/null; w 20
# KIND X: an empty cell with a comparator south of it.
cell_with_comparator(){ cmd "setblock $2 100 4 ae2:$1"; cmd "setblock $2 100 5 minecraft:comparator[facing=north]"; }
chamber(){ cmd "setblock $1 $2 $3 ae2:vibration_chamber"; }
cell_with_comparator energy_cell 332
cell_with_comparator dense_energy_cell 342
SMALL_GEN=("331 100 4" "333 100 4" "332 100 3" "332 101 4")
DENSE_GEN=("341 100 4" "343 100 4" "342 100 3" "342 101 4" "341 100 3" "343 100 3" "341 101 4" "343 101 4")
for p in "${SMALL_GEN[@]}" "${DENSE_GEN[@]}"; do
  # shellcheck disable=SC2086
  chamber $p
done
w 60
for x in 332 342; do
  name=$([ $x = 332 ] && echo "energy cell" || echo "dense energy cell")
  same "empty $name: no stored AE" "$(stored $x 100 4)" 0.0
  same "empty $name: fullness=0" "$(prop fullness $x 100 4)" 0
  same "empty $name: the comparator reads 0" "$(comparator_out $x 100 5)" 0
done
for p in "${SMALL_GEN[@]}"; do cmd "item replace block $p container.0 with minecraft:coal 64"; done
for p in "${DENSE_GEN[@]}"; do
  cmd "item replace block $p container.0 with minecraft:coal 64"
  for s in 1 2 3; do cmd "item replace block $p container.$s with ae2:speed_card"; done
done
eventually "energy cell: stored AE rises above 0" 10 20 "^yes" atleast 1 stored 332 100 4
eventually "energy cell: the comparator reads above 0" 10 10 "^yes" atleast 1 comparator_out 332 100 5
eventually "energy cell: reaches a quarter (50000 of 200000 AE)" 40 40 "^yes" atleast 50000 stored 332 100 4
eventually "energy cell: its fill look changes (fullness at least 1)" 10 10 "^yes" atleast 1 prop fullness 332 100 4
eventually "energy cell: the comparator reads at least 4" 10 10 "^yes" atleast 4 comparator_out 332 100 5
eventually "dense energy cell: stored AE passes the energy cell's whole capacity" 60 40 "^yes" atleast 200001 stored 342 100 4
eventually "dense energy cell: reaches a quarter (400000 of 1600000 AE)" 80 40 "^yes" atleast 400000 stored 342 100 4
eventually "dense energy cell: its fill look changes (fullness at least 1)" 10 10 "^yes" atleast 1 prop fullness 342 100 4
eventually "dense energy cell: the comparator reads at least 4" 10 10 "^yes" atleast 4 comparator_out 342 100 5
view energy-cells-charged 337 103 13 337 100 4
for p in "${SMALL_GEN[@]}" "${DENSE_GEN[@]}"; do cmd "setblock $p minecraft:air"; done
w 60
SMALL_KEPT=$(stored 332 100 4); DENSE_KEPT=$(stored 342 100 4)
SMALL_FULL=$(prop fullness 332 100 4); DENSE_FULL=$(prop fullness 342 100 4)
SMALL_CMP=$(comparator_out 332 100 5); DENSE_CMP=$(comparator_out 342 100 5)
w 100
same "energy cell keeps its AE without the generators ($SMALL_KEPT AE)" "$(stored 332 100 4)" "$SMALL_KEPT"
same "dense energy cell keeps its AE without the generators ($DENSE_KEPT AE)" "$(stored 342 100 4)" "$DENSE_KEPT"
echo "  energy cell: $SMALL_KEPT AE, fullness $SMALL_FULL, comparator $SMALL_CMP; dense: $DENSE_KEPT AE, fullness $DENSE_FULL, comparator $DENSE_CMP"

section "row 2: an empty energy cell beside a creative energy cell (AE2 Java: stays empty, fullness 0, comparator 0)"
cell_with_comparator energy_cell 352
cmd "setblock 351 100 4 ae2:creative_energy_cell"; w 100
same "the cell beside a creative cell holds no AE" "$(stored 352 100 4)" 0.0
same "and shows empty (fullness=0), as its own stored AE says" "$(prop fullness 352 100 4)" 0
same "and its comparator reads 0, as its own stored AE says" "$(comparator_out 352 100 5)" 0
view energy-cell-beside-creative 352 102 8 352 100 4
cmd "setblock 351 100 4 minecraft:air"; w 60
same "control: without the creative cell the same cell reads fullness=0 and comparator 0" "$(prop fullness 352 100 4) $(comparator_out 352 100 5)" "0 0"

# ---------------------------------------------------------------- 3 PartPlacement
section "row 3: parts and facades used on the block beside a cable bus go onto the cable bus"
pad 360 -4 376 16 100
c tp 364.5 100 6.5 >/dev/null; w 20
hand ae2:fluix_glass_cable
c look-at 364.5 100.0 4.5 >/dev/null; w 3; c use-item >/dev/null; w 10
check "a cable item used on the floor makes a cable bus" "$(blockstate 364 100 4)" "^ae2:cable_bus"
# What the crosshair is on.
aimed(){ c looking-at | python3 -c 'import json, sys; print(json.dumps(json.load(sys.stdin), sort_keys=True))'; }
# ITEM X Y Z: holding ITEM, looks at the point X Y Z on a block beside the bus and uses it.
use_at(){
  hand "$1"
  c look-at "$2" "$3" "$4" >/dev/null; w 3
  echo "  aimed at: $(aimed)"
  c use-item >/dev/null; w 10
}
c tp 364.5 100 6.5 >/dev/null; w 5
use_at ae2:terminal 364.5 100.0 4.9
check "a terminal used on the floor under the bus goes onto the bus's down side" "$(bdata 364 100 4)" 'p0: {nbt: {}, id: "ae2:terminal"}'
cmd "setblock 365 100 4 minecraft:stone"; w 3
c tp 363.5 100 5.5 >/dev/null; w 5
use_at 'ae2:facade[custom_data={item:"minecraft:oak_planks"}]' 365.0 100.15 4.85
check "a facade used on the west face of the block east of the bus goes onto the bus's east side" "$(bdata 364 100 4)" 'f5: "minecraft:oak_planks"'
cmd "setblock 363 100 4 minecraft:stone"; cmd "setblock 365 100 4 minecraft:air"; w 3
c tp 365.5 100 5.5 >/dev/null; w 5
use_at ae2:export_bus 364.0 100.15 4.85
check "an export bus used on the east face of the block west of the bus goes onto the bus's west side" "$(bdata 364 100 4)" 'p4: {nbt: {}, id: "ae2:export_bus"}'
check "the bus still holds its cable" "$(bdata 364 100 4)" 'cable: "ae2:fluix_glass_cable"'
cmd "setblock 363 100 4 minecraft:air"; w 3
view part-and-facade-on-bus 362.7 100.3 6.3 364.5 100.4 4.5
cmd "setblock 364 100 3 ae2:creative_energy_cell"; w 60
check "the placed terminal is a working node on the bus" "$(me_node 364 100 4 0)" "online=true.*active=true"
check "the placed export bus is a working node on the bus" "$(me_node 364 100 4 4)" "online=true.*active=true"

# ---------------------------------------------------------------- 4 quantum bridge
section "row 4: quantum network bridge carries the network and its storage to the far side"
pad 376 -4 392 48 100
c tp 381 106 22 >/dev/null; w 20
# CZ [PREFIX]: a flat 3x3 bridge centred on 381 100 CZ (PREFIX: an `execute ... run` for another dimension).
bridge(){
  local x z
  cmd "${2:-} setblock 381 100 $1 ae2:quantum_link"
  for x in 380 381 382; do for z in $(($1 - 1)) "$1" $(($1 + 1)); do
    [ "$x $z" = "381 $1" ] || cmd "${2:-} setblock $x 100 $z ae2:quantum_ring"
  done; done
}
me_network 380 100 0
A_IFACE=$ME_IFACE; B_IFACE="381 100 40"
# shellcheck disable=SC2086
cmd "setblock $ME_PORT ae2:fluix_glass_cable"
bridge 5
bridge 36
cmd "setblock 381 100 38 ae2:fluix_glass_cable"; cmd "setblock 381 100 39 ae2:fluix_glass_cable"; cmd "setblock $B_IFACE ae2:interface"
w 80
for z in 5 36; do
  same "bridge at z=$z forms: chamber" "$(prop qnb 381 100 $z)" link
  same "bridge at z=$z forms: edge" "$(prop qnb 381 100 $((z + 1)))" edge
  same "bridge at z=$z forms: corner" "$(prop qnb 380 100 $((z + 1)))" corner
done
# shellcheck disable=SC2086
me_offline "without singularities the far interface is offline" $B_IFACE
me_insert minecraft:diamond 12 && ok "12 diamonds stored on the near side" || no "12 diamonds stored on the near side" "$(me_iface_items)"
SINGULARITY='ae2:quantum_entangled_singularity[custom_data={"ae2:freq":424242L}]'
cmd "item replace block 381 100 5 container.0 with $SINGULARITY"
cmd "item replace block 381 100 36 container.0 with $SINGULARITY"
w 80
# shellcheck disable=SC2086
me_online "with matching singularities the far interface is online" $B_IFACE
# shellcheck disable=SC2086
same "the far interface is on the near controller's grid" "$(gridof $B_IFACE)" "$(gridof $ME_CONTROLLER)"
ME_IFACE=$B_IFACE
same "the far interface counts the 12 diamonds stored on the near side" "$(me_count minecraft:diamond)" 12
me_insert minecraft:emerald 7 && ok "7 emeralds stored from the far side" || no "7 emeralds stored from the far side" "$(me_iface_items)"
ME_IFACE=$A_IFACE
same "the near interface counts the 7 emeralds" "$(me_count minecraft:emerald)" 7
same "the chambers are lit" "$(prop power 381 100 5) $(prop power 381 100 36)" "on on"
view quantum-bridge 385 105 11 381 100 4
cmd "item replace block 381 100 36 container.0 with minecraft:air"; w 80
# shellcheck disable=SC2086
me_offline "taking one singularity out cuts the far side off" $B_IFACE

section "row 4: a pair across dimensions (overworld to the nether)"
NETHER="execute in minecraft:the_nether run"
cmd "$NETHER forceload add 376 32 392 48"
cmd "$NETHER tp @s 385 101 44"; w 60
cmd "$NETHER fill 376 99 32 392 99 48 minecraft:stone"; cmd "$NETHER fill 376 100 32 392 106 48 minecraft:air"; w 10
bridge 36 "$NETHER"
for z in 38 39; do cmd "$NETHER setblock 381 100 $z ae2:fluix_glass_cable"; done
cmd "$NETHER setblock $B_IFACE ae2:interface"; w 80
check "the player is in the nether" "$(c state | tr -d '\n ')" "minecraft:the_nether"
# shellcheck disable=SC2086
me_offline "nether side without a singularity: offline" $B_IFACE
cmd "$NETHER item replace block 381 100 36 container.0 with $SINGULARITY"; w 100
# shellcheck disable=SC2086
me_online "nether side with the matching singularity: online, powered from the overworld" $B_IFACE
ME_IFACE=$B_IFACE
same "the nether interface counts the 12 diamonds stored in the overworld" "$(me_count minecraft:diamond)" 12
ME_IFACE=$A_IFACE
view quantum-bridge-nether 385 105 44 381 100 38
cmd "$NETHER item replace block 381 100 36 container.0 with minecraft:air"; w 80
# shellcheck disable=SC2086
me_offline "nether side with its singularity taken out: offline again" $B_IFACE
cmd "$NETHER forceload remove all"
cmd "execute in minecraft:overworld run tp @s 381 106 22"; w 40

# ---------------------------------------------------------------- 6 toggle buses and quartz fiber
section "row 6: toggle bus and inverted toggle bus join their front side by redstone"
pad 416 -4 450 36 100
c tp 424 106 16 >/dev/null; w 20
# Z PART DIAMONDS: a network whose port cable carries PART eastwards to a cable and an interface.
toggle_rig(){
  me_network 420 100 "$1"
  bus_cell 421 100 $(($1 + 3)) "5=$2"
  cmd "setblock 422 100 $(($1 + 3)) ae2:fluix_glass_cable"; cmd "setblock 423 100 $(($1 + 3)) ae2:interface"
  w 60
  me_insert minecraft:diamond "$3" || no "diamonds stored for the $2 rig" "$(me_iface_items)"
}
SUB="423 100 3"
toggle_rig 0 ae2:toggle_bus 9
A_IFACE=$ME_IFACE
# shellcheck disable=SC2086
me_offline "toggle bus, no redstone: the sub-network is cut off" $SUB
cmd "setblock 421 101 3 minecraft:redstone_block"; w 60
# shellcheck disable=SC2086
me_online "toggle bus, redstone: the sub-network is online" $SUB
# shellcheck disable=SC2086
same "toggle bus, redstone: one grid with the controller" "$(gridof $SUB)" "$(gridof $ME_CONTROLLER)"
ME_IFACE=$SUB; same "toggle bus, redstone: the sub-network sees the 9 diamonds" "$(me_count minecraft:diamond)" 9; ME_IFACE=$A_IFACE
cmd "setblock 421 101 3 minecraft:air"; w 60
# shellcheck disable=SC2086
me_offline "toggle bus, redstone removed: cut off again" $SUB

SUB="423 100 13"
toggle_rig 10 ae2:inverted_toggle_bus 5
A_IFACE=$ME_IFACE
# shellcheck disable=SC2086
me_online "inverted toggle bus, no redstone: the sub-network is online" $SUB
# shellcheck disable=SC2086
same "inverted toggle bus, no redstone: one grid with the controller" "$(gridof $SUB)" "$(gridof $ME_CONTROLLER)"
cmd "setblock 421 101 13 minecraft:redstone_block"; w 60
# shellcheck disable=SC2086
me_offline "inverted toggle bus, redstone: the sub-network is cut off" $SUB
cmd "setblock 421 101 13 minecraft:air"; w 60
# shellcheck disable=SC2086
me_online "inverted toggle bus, redstone removed: online again" $SUB

section "row 6: quartz fiber shares power only"
SUB="423 100 23"
me_network 420 100 20
A_IFACE=$ME_IFACE
bus_cell 421 100 23
cmd "setblock $SUB ae2:interface"; cmd "setblock 424 100 23 ae2:drive"
cmd "item replace block 424 100 23 container.0 with ae2:item_storage_cell_1k"
w 60
# shellcheck disable=SC2086
me_offline "without a fiber the second network has no power" $SUB
bus_cell 421 100 23 "5=ae2:quartz_fiber"; cmd "setblock 422 100 23 ae2:fluix_glass_cable"; w 80
# shellcheck disable=SC2086
me_online "through the quartz fiber the second network is powered" $SUB
A_GRID=$(gridof 421 100 20); B_GRID=$(gridof $SUB)
echo "  grids: first $A_GRID, second $B_GRID"
if [ -n "$A_GRID" ] && [ -n "$B_GRID" ] && [ "$A_GRID" != "$B_GRID" ]; then ok "the two networks stay separate grids"; else no "the two networks stay separate grids" "$A_GRID / $B_GRID"; fi
me_insert minecraft:diamond 11 || no "diamonds into the first network" "$(me_iface_items)"
ME_IFACE=$SUB
same "the second network does not see the first's diamonds" "$(me_count minecraft:diamond)" 0
me_insert minecraft:emerald 6 || no "emeralds into the second network" "$(me_iface_items)"
same "the second network counts its own emeralds" "$(me_count minecraft:emerald)" 6
ME_IFACE=$A_IFACE
same "the first network does not see the second's emeralds" "$(me_count minecraft:emerald)" 0
same "the first network counts its own diamonds" "$(me_count minecraft:diamond)" 11
# Real AE across a fiber: a generator on one side, the only energy cell on the other.
cmd "setblock 440 100 4 ae2:vibration_chamber"; bus_cell 441 100 4 "5=ae2:quartz_fiber"; cmd "setblock 442 100 4 ae2:energy_cell"; w 60
same "the far energy cell starts empty" "$(stored 442 100 4)" 0.0
cmd "item replace block 440 100 4 container.0 with minecraft:coal 2"
eventually "AE made on one side of a fiber is stored in the energy cell on the other" 20 20 "^yes" atleast 1000 stored 442 100 4
view quartz-fiber 424 104 28 422 100 22

# ---------------------------------------------------------------- 7 vibration chamber
section "row 7: a vibration chamber burns coal into an unpowered energy cell"
pad 456 -4 470 12 100
c tp 462 103 9 >/dev/null; w 20
cmd "setblock 460 100 4 ae2:vibration_chamber"; cmd "setblock 461 100 4 ae2:energy_cell"; w 60
same "the energy cell starts with no AE" "$(stored 461 100 4)" 0.0
cmd "item replace block 460 100 4 container.0 with minecraft:coal 4"; w 40
check "the chamber is lit" "$(blockstate 460 100 4)" "powered=true"
check "one coal was taken to burn, three wait" "$(c container 460 100 4 | tr -d '\n ')" '"count":3'
eventually "AE arrives in the energy cell" 10 20 "^yes" atleast 1 stored 461 100 4
view vibration-chamber 462 102 8 460.5 100.5 4.5
chamber_done(){ echo "$(blockstate 460 100 4) $(c container 460 100 4 | tr -d '\n ')"; }
eventually "the chamber burns all 4 coal and goes out" 60 40 "powered=false" chamber_done
nocheck "no coal is left in the chamber" "$(c container 460 100 4)" "minecraft:coal"
w 60
VIB_AE=$(stored 461 100 4)
echo "  energy cell after 4 coal: $VIB_AE AE (AE2: 4 x 1600 burn ticks x 5 AE = 32000)"
same "4 coal delivered 32000 AE to the energy cell" "$(printf '%.0f' "$VIB_AE")" 32000
cmd "setblock 462 100 4 ae2:interface"; w 60
me_online "the stored AE powers a device on that network" 462 100 4
w 200
VIB_USED=$(stored 461 100 4)
echo "  energy cell after the interface ran on it: $VIB_USED AE"
same "the device drains the cell's stored AE" "$(python3 -c 'import sys; a, b = map(float, sys.argv[1:]); print("yes" if 0 < b < a - 100 else "no")' "$VIB_AE" "$VIB_USED")" yes

# ---------------------------------------------------------------- 5 TickRates, with AE2's own timing on
section "row 5: after a restart with AE2_PERF, energy cells kept their AE; idle import buses sleep and wake"
rm -f "$GAME_DIR/ae2-perf.log" "$KIT_ROOT/ae2-perf.log"
cmd "forceload remove all"
c tp 504 104 10 >/dev/null; w 20
export AE2_PERF=1
kit_relaunch
c tp 340 104 12 >/dev/null; w 100
same "after the restart the energy cell holds the same AE" "$(stored 332 100 4)" "$SMALL_KEPT"
same "after the restart the dense energy cell holds the same AE" "$(stored 342 100 4)" "$DENSE_KEPT"
same "after the restart both keep their fill look" "$(prop fullness 332 100 4) $(prop fullness 342 100 4)" "$SMALL_FULL $DENSE_FULL"
same "after the restart both keep their comparator reading" "$(comparator_out 332 100 5) $(comparator_out 342 100 5)" "$SMALL_CMP $DENSE_CMP"

pad 492 -4 544 14 100
c tp 516 106 12 >/dev/null; w 20
channelmode infinite
me_network 496 100 0
for x in $(seq 497 536); do bus_cell "$x" 100 3; cmd "setblock $x 100 4 minecraft:chest"; done
w 100
PERF=
for f in "$GAME_DIR/ae2-perf.log" "$KIT_ROOT/ae2-perf.log"; do [ -f "$f" ] && PERF=$f; done
# AE2's block entity runs a tick (`be_run` calls), over the first full 200-tick window after now.
be_runs(){
  local n; w 100; n=$(grep -c '^server' "$PERF")
  for _ in $(seq 1 30); do [ "$(grep -c '^server' "$PERF")" -ge $((n + 2)) ] && break; w 50; done
  grep '^server' "$PERF" | tail -1 | grep -o ' be_run [0-9.]* ([0-9.]*)' | sed 's/.*(\(.*\))/\1/'
}
if [ -z "$PERF" ]; then
  no "AE2_PERF writes ae2-perf.log" "no file"
else
  BASE=$(be_runs)
  for x in $(seq 497 536); do bus_cell "$x" 100 3 "3=ae2:import_bus"; done
  w 100
  ACTIVE=$(for x in $(seq 497 536); do me_node "$x" 100 3 3; done | grep -c "active=true")
  same "all 40 import buses are on the network with a channel" "$ACTIVE" 40
  IDLE_RUNS=$(be_runs)
  for x in $(seq 497 536); do for s in 0 1 2 3; do cmd "item replace block $x 100 4 container.$s with minecraft:cobblestone 64"; done; done
  BUSY_RUNS=$(be_runs)
  echo "  AE2 block entity runs a tick: no buses $BASE, 40 idle buses $IDLE_RUNS, 40 working buses $BUSY_RUNS (40 awake buses would add 40)"
  same "40 idle buses add far fewer than 40 runs a tick (they sleep)" "$(python3 -c 'import sys; b, i = map(float, sys.argv[1:]); print("yes" if 0 < i - b < 8 else "no")' "$BASE" "$IDLE_RUNS")" yes
  same "working buses run more often than idle ones (the measure sees wakes)" "$(python3 -c 'import sys; b, i, w = map(float, sys.argv[1:]); print("yes" if w - b > 2 * (i - b) else "no")' "$BASE" "$IDLE_RUNS" "$BUSY_RUNS")" yes
fi
for x in $(seq 497 536); do cmd "data merge block $x 100 4 {Items:[]}"; done
w 200
nocheck "the chests are empty again before the wake check" "$(c container 510 100 4)" "minecraft:"
STORED_BEFORE=$(me_count minecraft:diamond)
w 200
t0=$(gametime)
c container 510 100 4 minecraft:diamond 1 >/dev/null
took=
for _ in $(seq 1 60); do
  c container 510 100 4 | grep -q diamond || { took=$(($(gametime) - t0)); break; }
  w 2
done
echo "  an idle bus took the diamond after ${took:-more than 120} ticks (ImportBus tick rate 5 to 40)"
if [ -n "$took" ] && [ "$took" -le 60 ]; then ok "an idle import bus wakes and takes a new item within 60 ticks"; else no "an idle import bus wakes and takes a new item" "${took:-never}"; fi
same "the item arrived in network storage" "$(($(me_count minecraft:diamond) - STORED_BEFORE))" 1
channelmode default
check "the mode is back to default" "$(ae2say ae2 channelmode)" "default"
rm -f "$KIT_ROOT/ae2-perf.log"
