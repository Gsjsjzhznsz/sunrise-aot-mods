#!/bin/bash
# Six AE2 base rows in game: portable cells, IO port filling/fullness/cards, condenser, pattern access terminal, wireless
# range and boosters, and a crafting CPU named in an anvil.
# WORLD=AE2TestStorage EVIDENCE=docs/evidence/ae2-base/storage_devices EVIDENCE_NAME=ae2-storage-devices tests/ingame.sh tests/ae2/storage_devices.sh
if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  exec "$(cd "$(dirname "$0")/../.." && pwd)/tests/ingame.sh" "$0"
fi
. "$KIT_ROOT/tests/ae2/lib.sh"

# GUI points below assume the kit's 534x300 GUI (the offscreen window), as the planner suite's clicks do.
blk(){ ae2say data get block "$@"; }
screen_title(){ c screen | python3 -c 'import json, sys; print(" ".join(t["text"] for t in json.load(sys.stdin).get("title", [])))'; }
screen_kind(){ c state | python3 -c 'import json, sys; print(json.load(sys.stdin)["screen"])'; }
# The first hotbar slot's item components (a charged cell's power and contents).
held_power(){ c inventory | python3 -c '
import json, re, sys
h = json.load(sys.stdin)["hotbar"][0]
m = re.search(r"internalCurrentPower:([0-9.]+)d", h.get("components") or "")
print(m.group(1) if m else "none")'; }
held_components(){ c inventory | python3 -c 'import json, sys; print(json.load(sys.stdin)["hotbar"][0].get("components"))'; }
carried_item(){ c screen | python3 -c 'import json, sys; d = json.load(sys.stdin)["carried"]; print(d["item"] if d else "none")'; }
inv_count(){ c inventory | python3 -c 'import json, sys; print(json.load(sys.stdin)["counts"].get(sys.argv[1], 0))' "$1"; }
num_lt(){ python3 -c 'import sys; sys.exit(0 if float(sys.argv[1]) < float(sys.argv[2]) else 1)' "$1" "$2"; }
clear_hotbar(){ local i; for i in 0 1 2 3 4 5 6 7 8; do cmd "item replace entity @s hotbar.$i with minecraft:air"; done; }
# POS PATTERN: polls the block's data every poll until the pattern shows, returns the game ticks it took (0-based from now).
ticks_until(){
  local at=$1 pat=$2 t0 t1 i
  t0=$(gametime)
  for i in $(seq 1 120); do blk $at | grep -q -- "$pat" && break; done
  t1=$(gametime); echo $((t1 - t0))
}

pad 200 -4 262 40 100
c tp 208 101 8 >/dev/null; w 20

# ---------------------------------------------------------------------------------------------------------------------
section "portable item cell: the item menu opens, stores and extracts, and uses charge"
clear_hotbar
cmd "gamemode creative"
cmd "item replace entity @s hotbar.0 with ae2:portable_item_cell_1k[custom_data={internalCurrentPower:20000.0d}] 1"; w 3; c select 1 >/dev/null
c use-item >/dev/null; w 10
check "using a charged portable item cell opens its screen" "$(screen_title)" "Portable Cell"
shot portable-item-cell-screen
cmd "item replace entity @s hotbar.8 with minecraft:cobblestone 64"; w 3
c click-slot 8 >/dev/null; w 2; c click-at 185 92 >/dev/null; w 5
check "64 cobblestone are in the cell (creative)" "$(held_components)" 'a:\[L;64L\],k:\["minecraft:cobblestone|0|0|"\]'
same "creative insert costs no charge" "$(held_power)" "20000.0"
cmd "gamemode survival"; w 5
c click-at 185 92 >/dev/null; w 3
same "a click on the list entry picks up the stack" "$(carried_item)" "minecraft:cobblestone"
c click-slot 9 >/dev/null; w 3
nocheck "the cell is empty after the stack was taken out" "$(held_components)" "ae2:cell"
same "the cobblestone is in the inventory" "$(inv_count minecraft:cobblestone)" 64
if num_lt "$(held_power)" 20000; then ok "survival extraction used charge ($(held_power) left of 20000)"; else no "survival extraction used charge" "$(held_power)"; fi
c close >/dev/null; w 5
same "the screen closes cleanly" "$(screen_kind)" playing

section "portable fluid cell: stores a bucket of water and gives it back for charge"
clear_hotbar; cmd "gamemode creative"
cmd "item replace entity @s hotbar.0 with ae2:portable_fluid_cell_1k[custom_data={internalCurrentPower:20000.0d}] 1"; w 3; c select 1 >/dev/null
c use-item >/dev/null; w 10
check "using a charged portable fluid cell opens its screen" "$(screen_title)" "Portable Cell"
cmd "item replace entity @s hotbar.8 with minecraft:water_bucket 1"; w 3
c click-slot 8 >/dev/null; w 2; c click-at 185 92 >/dev/null; w 5
check "the cell holds 1000 mB of water" "$(held_components)" 'a:\[L;1000L\],k:\["~minecraft:water|0|0|"\]'
same "the bucket in the hand is now empty" "$(carried_item)" "minecraft:bucket"
shot portable-fluid-cell-screen
cmd "gamemode survival"; w 5
# An open cell draws power each tick, so the bucket's cost is the drop over a click minus the drop over the same time idle.
P0=$(held_power); w 8; P1=$(held_power)
c click-at 185 92 >/dev/null; w 8; P2=$(held_power)
same "a click on the water entry fills the carried bucket" "$(carried_item)" "minecraft:water_bucket"
extra=$(python3 -c 'import sys; p0, p1, p2 = map(float, sys.argv[1:]); print(round((p1 - p2) - (p0 - p1), 2))' "$P0" "$P1" "$P2")
echo "  charge $P0, $P1 after 8 idle ticks, $P2 after 8 ticks with the bucket taken: $extra AE more than idle"
if python3 -c 'import sys; sys.exit(0 if 0.4 <= float(sys.argv[1]) <= 1.6 else 1)' "$extra"; then ok "survival extraction of one bucket costs 1 AE over the idle drain"; else no "survival extraction of one bucket costs 1 AE over the idle drain" "$extra AE"; fi
c close >/dev/null; w 5
same "the screen closes cleanly" "$(screen_kind)" playing
cmd "gamemode creative"; clear_hotbar

# ---------------------------------------------------------------------------------------------------------------------
section "io port: filling direction, fullness modes and cards"
me_network 204 100 0
IO="$ME_PORT"; IO_DRIVE="$ME_DRIVE"
me_online "the network is online" $ME_CONTROLLER
me_insert minecraft:diamond 10 || no "diamonds stored" "$(me_iface_items)"
me_insert minecraft:iron_ingot 20 || no "iron stored" "$(me_iface_items)"
cmd "setblock $IO ae2:io_port"; w 10
io_open(){ face $IO 2; c interact $IO >/dev/null; w 8; }
io_open
check "the IO port screen opens" "$(screen_title)" "IO Port"
shot io-port-screen
c click-at 267 92 >/dev/null; w 5
check "the direction button switches the port to filling the cell (mode 1)" "$(blk $IO)" "mode: 1L"
cmd "item replace entity @s hotbar.8 with ae2:item_storage_cell_1k 1"; w 3
c click-slot 8 >/dev/null; w 2; c click-slot 100000 >/dev/null; w 40
d=$(blk $IO)
check "empty mode: the filled cell stays in the input slot" "$d" "Slot: 0b"
check "the cell took the network's 10 diamonds and 20 iron" "$d" 'a: \[L; 10L, 20L\]'
c close >/dev/null; w 3
same "the network no longer holds diamonds" "$(me_count minecraft:diamond)" 0
io_open
c click-at 167 83 >/dev/null; w 20
d=$(blk $IO)
check "work-done mode (full: 1): the cell moves to the output slot" "$d" "full: 1L"
check "the cell is in output slot 6" "$d" "Slot: 6b"
nocheck "and left input slot 0" "$d" "Slot: 0b"
c click-at 167 83 >/dev/null; w 5
check "fullness button cycles on to full mode (full: 2)" "$(blk $IO)" "full: 2L"
c close >/dev/null; w 3

cobble_net(){ cmd "item replace block $IO_DRIVE container.0 with ae2:item_storage_cell_64k[custom_data={\"ae2:cell\":{a:[L;20000L],k:[\"minecraft:cobblestone|0|0|\"]}}] 1"; w 20; }
io_reset(){ local s; for s in 0 6 12 13 14; do cmd "item replace block $IO container.$s with minecraft:air"; done; w 3; cobble_net; }
io_run(){ cmd "item replace block $IO container.0 with ae2:item_storage_cell_1k 1"; }
io_reset
t0=$(gametime); io_run; w 4
check "full mode: a cell that is still filling stays in the input" "$(blk $IO)" "Slot: 0b"
ticks_until "$IO" "Slot: 6b" >/dev/null; T0=$(( $(gametime) - t0 ))
check "full mode: the full 1k cell (8128 cobblestone) moves to the output" "$(blk $IO)" 'a: \[L; 8128L\]'
echo "  ticks to fill a 1k cell with no cards: $T0"
if [ "$T0" -ge 24 ]; then ok "no cards: 256 operations a tick take at least 24 ticks ($T0)"; else no "no cards: 256 operations a tick take at least 24 ticks" "$T0"; fi

io_reset
for s in 12 13 14; do cmd "item replace block $IO container.$s with ae2:speed_card 1"; done; w 3
t0=$(gametime); io_run; ticks_until "$IO" "Slot: 6b" >/dev/null; T3=$(( $(gametime) - t0 ))
check "three speed cards: the same cell is full" "$(blk $IO)" 'a: \[L; 8128L\]'
echo "  ticks to fill a 1k cell with three speed cards: $T3"
if [ "$T3" -le 12 ]; then ok "three speed cards (2048 operations a tick) fill it within 12 ticks ($T3)"; else no "three speed cards fill it within 12 ticks" "$T3"; fi
if [ "$((T3 * 2))" -lt "$T0" ]; then ok "three speed cards are more than twice as fast as none ($T3 against $T0)"; else no "speed cards are faster" "$T3 against $T0"; fi

io_reset
cmd "item replace block $IO container.12 with ae2:redstone_card 1"; w 5
io_open
c click-at 167 103 >/dev/null; w 3; c click-at 167 103 >/dev/null; w 3
check "the redstone card's button sets active-with-signal (redstone: 2)" "$(blk $IO)" "redstone: 2L"
shot io-port-redstone-card
c close >/dev/null; w 3
io_run; w 40
d=$(blk $IO)
check "redstone card, no signal: the cell stays in the input" "$d" "Slot: 0b"
nocheck "redstone card, no signal: nothing was moved" "$d" "a: \[L"
cmd "setblock 205 100 4 minecraft:redstone_block"; w 40
d=$(blk $IO)
check "redstone card, signal on: the port works and fills the cell" "$d" 'a: \[L; 8128L\]'
check "and moves the full cell out" "$d" "Slot: 6b"
cmd "setblock 205 100 4 minecraft:air"

# ---------------------------------------------------------------------------------------------------------------------
section "condenser: trash, matter balls and singularities"
C1="240 100 10"; C2="245 100 10"; C3="250 100 10"
for p in "$C1" "$C2" "$C3"; do cmd "setblock $p ae2:condenser"; done; w 5
cond_open(){ face $1 $2 $3 2; c interact $1 $2 $3 >/dev/null; w 8; }
cond_feed(){ # N stacks of 64 cobblestone through the input slot
  local i; for i in $(seq 1 "$1"); do cmd "item replace entity @s hotbar.8 with minecraft:cobblestone 64"; w 2; c click-slot 8 >/dev/null; w 1; c click-slot 100000 >/dev/null; w 3; done
}
clear_hotbar
cond_open $C1
check "the condenser screen opens" "$(screen_title)" "Condenser"
shot condenser-screen
cond_feed 1
d=$(blk $C1)
check "trash mode: the stack was destroyed (no items kept)" "$d" "storedPower: 0.0d"
nocheck "trash mode makes no product" "$d" "Items"
c click-at 316 112 >/dev/null; w 3
check "the output button switches to matter balls (mode 1)" "$(blk $C1)" "mode: 1L"
cmd "item replace entity @s hotbar.7 with ae2:cell_component_1k 1"; w 3
c click-slot 7 >/dev/null; w 2; c click-slot 100002 >/dev/null; w 3
cond_feed 4
d=$(blk $C1)
check "matter balls: 256 items made one matter ball in the output" "$d" 'Slot: 1b, id: "ae2:matter_ball"'
check "and the matter ball count is 1" "$d" 'count: 1, Slot: 1b'
check "the 256 items left no power over" "$d" "storedPower: 0.0d"
shot condenser-matter-ball
c close >/dev/null; w 3

cond_open $C2
c click-at 316 112 >/dev/null; w 3; c click-at 316 112 >/dev/null; w 3
check "singularity mode (mode 2)" "$(blk $C2)" "mode: 2L"
cmd "item replace entity @s hotbar.7 with ae2:cell_component_64k 1"; w 3
c click-slot 7 >/dev/null; w 2; c click-slot 100002 >/dev/null; w 3
ae2say data merge block $C2 '{storedPower:255936.0d}' >/dev/null; w 3
check "a 64k component keeps 255936 power below the singularity cost" "$(blk $C2)" "storedPower: 255936.0d"
cond_feed 1
d=$(blk $C2)
check "singularities: 64 more items reached 256000 and made a singularity" "$d" 'count: 1, Slot: 1b, id: "ae2:singularity"'
shot condenser-singularity
c close >/dev/null; w 3

cond_open $C3
c click-at 316 112 >/dev/null; w 3; c click-at 316 112 >/dev/null; w 3
cmd "item replace entity @s hotbar.7 with ae2:cell_component_1k 1"; w 3
c click-slot 7 >/dev/null; w 2; c click-slot 100002 >/dev/null; w 3
ae2say data merge block $C3 '{storedPower:255936.0d}' >/dev/null; w 10
d=$(blk $C3)
nocheck "a 1k component (8192 power) never makes a singularity" "$d" "singularity"
p=$(echo "$d" | grep -o 'storedPower: [0-9.]*' | grep -o '[0-9.]*$')
if num_lt "$p" 8193; then ok "and holds at most its 8192 power ($p)"; else no "a 1k component holds at most 8192 power" "$p"; fi
c close >/dev/null; w 3
cmd "setblock 240 101 10 minecraft:hopper[facing=down]"; cmd "item replace block 240 101 10 container.0 with minecraft:cobblestone 5"; w 100
check "a hopper above the condenser fed its input (5 items are 5 power)" "$(blk $C1)" "storedPower: 5.0d"

# ---------------------------------------------------------------------------------------------------------------------
section "pattern access terminal: lists a provider and moves a pattern"
me_network 204 100 14
PROV="$ME_PORT"; CABLE="205 100 16"
me_online "the network is online" $ME_CONTROLLER
cmd "setblock $PROV ae2:pattern_provider"; w 5
hand ae2:pattern_access_terminal
c tp 208.5 100 16.5 >/dev/null; w 3; c look-at block $CABLE >/dev/null; w 3
c interact $CABLE >/dev/null; w 5
check "the pattern access terminal was placed on the cable" "$(c block 206 100 16)" "ae2:pattern_access_terminal"
me_online "the terminal is on the network" 206 100 16
cmd "item replace entity @s hotbar.0 with minecraft:air"
c interact 206 100 16 >/dev/null; w 10
check "the pattern access terminal screen opens" "$(screen_title)" "Pattern Access Terminal"
shot pattern-access-terminal-lists-provider
cmd "item replace entity @s hotbar.7 with ae2:processing_pattern[custom_data={\"ae2:pattern\":{in:[\"1*minecraft:birch_log|0|0|\"],out:[\"4*minecraft:birch_planks|0|0|\"]}}] 1"; w 3
c click-slot 7 >/dev/null; w 2; c click-at 185 110 >/dev/null; w 8
check "a click on the listed provider's first slot put the pattern into the provider" "$(blk $PROV)" 'out: \["4\*minecraft:birch_planks'
check "and it is in the provider's slot 0" "$(blk $PROV)" "Slot: 0b"
shot pattern-access-terminal-pattern-inserted
c click-at 185 110 >/dev/null; w 8
same "a click on the pattern lifts it out" "$(carried_item)" "ae2:processing_pattern"
c click-slot 7 >/dev/null; w 3
nocheck "the provider is empty again" "$(blk $PROV)" "Slot:"
c close >/dev/null; w 3

# ---------------------------------------------------------------------------------------------------------------------
section "wireless access point: linking, range and boosters"
me_network 204 100 24
WAP="205 100 27"
me_online "the network is online" $ME_CONTROLLER
cmd "setblock $WAP ae2:wireless_access_point[facing=south]"; w 20
me_online "the access point is on the network" $WAP
clear_hotbar
cmd "item replace entity @s hotbar.8 with ae2:wireless_terminal 1"; cmd "item replace entity @s hotbar.7 with ae2:wireless_crafting_terminal 1"; w 3
face $WAP 2; c interact $WAP >/dev/null; w 8
check "the access point screen opens" "$(screen_title)" "ME Wireless Access Point"
c click-slot 8 >/dev/null; w 2; c click-slot 100001 >/dev/null; w 10
check "the wireless terminal was linked and moved to the out slot" "$(blk $WAP)" 'ae2:link": \[I; 205, 100, 27\].*Slot: 2b, id: "ae2:wireless_terminal"'
c click-slot 100002 >/dev/null; w 2; c click-slot 8 >/dev/null; w 3
c click-slot 7 >/dev/null; w 2; c click-slot 100001 >/dev/null; w 10
check "the wireless crafting terminal was linked too" "$(blk $WAP)" 'Slot: 2b, id: "ae2:wireless_crafting_terminal"'
c click-slot 100002 >/dev/null; w 2; c click-slot 7 >/dev/null; w 3
shot wireless-access-point-screen
c close >/dev/null; w 3
check "the linked terminal carries its access point" "$(c inventory | python3 -c 'import json, sys; print([h for h in json.load(sys.stdin)["hotbar"] if h["slot"] == 8][0].get("components"))')" 'ae2:link":\[I;205,100,27\]'
# SLOT PLACE: tp to X Z, then try to open the terminal in hotbar slot SLOT (1-based); prints the screen title or "closed".
wt_try(){
  c select "$1" >/dev/null; c use-item >/dev/null; w 10
  if [ "$(screen_kind)" = container ]; then screen_title; else echo closed; fi
  c close >/dev/null; w 3
}
tpx(){ c tp "$1.5" 100 27.5 >/dev/null; w 5; }
tpx 215
check "10 m, no boosters: the wireless terminal opens" "$(wt_try 9)" "Wireless Terminal"
check "10 m, no boosters: the wireless crafting terminal opens" "$(wt_try 8)" "Wireless Crafting Terminal"
tpx 225
same "20 m, no boosters (range 16): the wireless terminal does not open" "$(wt_try 9)" closed
same "20 m, no boosters: the wireless crafting terminal does not open" "$(wt_try 8)" closed
cmd "item replace block $WAP container.0 with ae2:wireless_booster 4"; w 10
check "20 m, 4 boosters (range 24): the wireless terminal opens" "$(wt_try 9)" "Wireless Terminal"
check "20 m, 4 boosters: the wireless crafting terminal opens" "$(wt_try 8)" "Wireless Crafting Terminal"
tpx 235
same "30 m, 4 boosters (range 24): the wireless terminal does not open" "$(wt_try 9)" closed
cmd "item replace block $WAP container.0 with ae2:wireless_booster 16"; w 10
check "30 m, 16 boosters (range 80): the wireless terminal opens" "$(wt_try 9)" "Wireless Terminal"
check "30 m, 16 boosters: the wireless crafting terminal opens" "$(wt_try 8)" "Wireless Crafting Terminal"
c select 9 >/dev/null; c use-item >/dev/null; w 10
shot wireless-terminal-in-range
same "the terminal is open before walking away" "$(screen_kind)" container
cmd "item replace block $WAP container.0 with minecraft:air"; w 10
w 20
same "the open terminal closes when the range shrinks below the distance" "$(screen_kind)" playing

# ---------------------------------------------------------------------------------------------------------------------
section "crafting CPU named in an anvil"
clear_hotbar
cmd "setblock 250 100 25 minecraft:anvil"; w 5
cmd "item replace entity @s hotbar.8 with ae2:4k_crafting_storage 1"; w 3
face 250 100 25 2; c interact 250 100 25 >/dev/null; w 8
check "the anvil screen opens" "$(screen_title)" "Repair"
c click-slot 8 >/dev/null; w 2; c click-slot 600 >/dev/null; w 5
c click-at 290 97 >/dev/null; w 2
c key ctrl down >/dev/null; c key a tap >/dev/null; c key ctrl up >/dev/null; w 2
c type "Big Brain" >/dev/null; w 5
check "the anvil offers the renamed storage block" "$(c menu | python3 -c 'import json, sys; d = json.load(sys.stdin); print(d["name"], d["info"]["result"])')" "Big Brain ae2:4k_crafting_storage"
c click-slot 650 >/dev/null; w 3; c click-slot 8 >/dev/null; w 3
c close >/dev/null; w 3
check "the taken item carries the custom name" "$(c inventory | python3 -c 'import json, sys; print([h for h in json.load(sys.stdin)["hotbar"] if h["slot"] == 8][0].get("components"))')" 'minecraft:custom_name":"Big Brain"'

me_network 204 100 34
CPU="205 100 37"; TERM_CABLE="205 100 36"
me_online "the network is online" $ME_CONTROLLER
cpu_status_shot(){ # NAME: open the terminal's crafting status tab and save the frame
  face 206 100 36 3; c interact 206 100 36 >/dev/null; w 8
  c click-at 350 73 >/dev/null; w 15
  shot "$1"; c close >/dev/null; w 3
}
# An unnamed CPU first (the reference frame), then the renamed block in its place.
cmd "setblock $CPU ae2:4k_crafting_storage"; w 20
hand ae2:terminal
c tp 208.5 100 36.5 >/dev/null; w 3; c look-at block $TERM_CABLE >/dev/null; w 3
c interact $TERM_CABLE >/dev/null; w 5
cmd "item replace entity @s hotbar.0 with minecraft:air"
me_online "the terminal is on the network" 206 100 36
check "the unnamed storage block forms a CPU" "$(c block $CPU)" "structure=true"
cpu_status_shot cpu-status-unnamed
cmd "setblock $CPU minecraft:air"; w 10
cmd "item replace entity @s hotbar.0 with minecraft:air"
c select 9 >/dev/null; face 205 100 37 3; c place $CPU >/dev/null; w 20
check "the renamed block formed a CPU" "$(c block $CPU)" "structure=true"
check "the block entity keeps the custom name" "$(blk $CPU)" 'minecraft:custom_name": "Big Brain"'
face 205 100 37 3; c interact $CPU >/dev/null; w 8
check "the renamed block opens the CPU screen" "$(screen_title)" "4k Crafting Storage"
c close >/dev/null; w 3
cpu_status_shot cpu-status-named
named_differs(){ python3 - "$EVIDENCE_STEM-cpu-status-unnamed.png" "$EVIDENCE_STEM-cpu-status-named.png" <<'PY'
import sys
from PIL import Image, ImageChops
a, b = (Image.open(p).convert("RGB") for p in sys.argv[1:3])
box = (330, 245, 530, 275)  # the first CPU row's name line in the 1600x900 frame
print(sum(1 for px in ImageChops.difference(a.crop(box), b.crop(box)).getdata() if px != (0, 0, 0)))
PY
}
n=$(named_differs)
echo "  pixels that differ in the first CPU row's name line, named against unnamed: $n"
if [ "$n" -gt 0 ]; then ok "the crafting status list shows the CPU under another label than CPU #1"; else no "the crafting status list shows the CPU's custom name" "the named CPU's row is pixel-identical to the unnamed one's (CPU #1); autocraft::cpu_name returns no name for the renamed block"; fi
