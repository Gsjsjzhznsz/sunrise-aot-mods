#!/bin/bash
# AE2 base world and tool behaviours in game. tests/ingame.sh tests/ae2/world_tools.sh
if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  exec "$(cd "$(dirname "$0")/../.." && pwd)/tests/ingame.sh" "$0"
fi
. "$KIT_ROOT/tests/ae2/lib.sh"

blockstate(){ c block "$@" | python3 -c 'import json, sys; print(json.load(sys.stdin)["state"])'; }
prop(){ blockstate "$2" "$3" "$4" | grep -o "[[,]$1=[a-z0-9_]*" | cut -d= -f2; }
bdata(){ ae2say data get block "$@"; }
chat(){ c messages 12 | python3 -c 'import json, sys; d = json.load(sys.stdin); print("\n".join(str(m) for m in d.get("chat", [])))'; }
# COMMAND: typed by the player (so the command has a player), then the newest chat lines.
typed(){ c chat "/$*" >/dev/null; w 10; chat; }
dimension(){ c state | python3 -c 'import json, sys; print(json.load(sys.stdin)["dimension"])'; }
position(){ c state | python3 -c 'import json, sys; print(" ".join(str(int(v // 1)) for v in json.load(sys.stdin)["player"]["position"]))'; }
holding(){ c inventory | python3 -c 'import json, sys; h = json.load(sys.stdin)["held"] or {}; print(h.get("item"), h.get("components", ""))'; }
carried_items(){ c inventory | python3 -c 'import json, sys; print(" ".join("%sx%d" % kv for kv in sorted(json.load(sys.stdin)["counts"].items())))'; }
hotbar(){ c inventory | python3 -c 'import json, sys; [print(s["slot"], s["item"], s["count"], s.get("components", "")) for s in json.load(sys.stdin)["hotbar"] if s.get("item")]'; }
count_in(){ c container "$@" | python3 -c 'import json, sys; print(sum(s["count"] for s in json.load(sys.stdin).get("slots", []) if s))'; }
light_at(){ c light "$1" "$2" "$3" "$1" "$2" "$3" | python3 -c 'import json, sys; print(int(json.load(sys.stdin)["block"], 16))'; }
has_adv(){ ae2say "execute if entity @s[advancements={ae2:main/$1=true}]"; }
yes_if(){ python3 -c 'import sys; print("yes" if eval(sys.argv[1]) else "no")' "$1"; }
# NAME EX EY EZ TX TY TZ: a screenshot from E towards T, with no HUD.
view(){
  cmd "gamemode spectator"; c tp "$2" "$3" "$4" >/dev/null; w 10; c look-at "$5" "$6" "$7" >/dev/null
  c key f1 tap >/dev/null; w 30; shot "$1"; c key f1 tap >/dev/null
  cmd "gamemode creative"; w 3
}
# FILE...: how many frames hold pixels unlike the median of all (particles), in the middle of the picture.
frames_with_motion(){
  python3 - "$@" <<'PY'
import sys
import numpy as np
from PIL import Image
frames = [np.asarray(Image.open(f).convert("RGB"), dtype=np.int16)[150:750, 500:1100] for f in sys.argv[1:]]
median = np.median(np.stack(frames), axis=0)
print(sum(1 for f in frames if int((np.abs(f - median).max(axis=2) > 40).sum()) > 4))
PY
}
# NAME: 40 frames of whatever stands at 8 101 8 in front of a black wall; prints the frames with particles.
spark_frames(){
  local tmp i files=()
  tmp=$(mktemp -d)
  cmd "gamemode spectator"; c tp 8.5 100.2 10.8 >/dev/null; w 5; c look-at 8.5 101.5 8.5 >/dev/null; c key f1 tap >/dev/null; w 40
  for i in $(seq 1 40); do c screenshot "$tmp/$i.png" >/dev/null; files+=("$tmp/$i.png"); w 3; done
  c screenshot "$EVIDENCE_STEM-$1.png" >/dev/null
  c key f1 tap >/dev/null; cmd "gamemode creative"
  frames_with_motion "${files[@]}"
  rm -rf "$tmp"
}
# NAME TYPE SEED: a new creative world from the title screen; TYPE is default or flat.
new_world(){
  cmd "forceload remove all"
  c pause >/dev/null; c click save-and-quit-to-title >/dev/null; c wait-for screen title --timeout 120 >/dev/null
  c click singleplayer >/dev/null; c click create-new-world >/dev/null; c wait-for widget game-mode >/dev/null
  c type --field name --replace "$1" >/dev/null
  c click game-mode >/dev/null; c click game-mode >/dev/null
  c click world >/dev/null; [ "$2" = flat ] && c click world-type >/dev/null
  c type --field seed "$3" >/dev/null
  c click create-new-world >/dev/null
  c --timeout 300 wait-ready >/dev/null
  local k
  for k in "time set day" "gamerule advance_time false" "weather clear" "difficulty peaceful" "gamemode creative"; do cmd "$k"; done
  w 20
  echo "  world: $(c state | python3 -c 'import json, sys; d = json.load(sys.stdin); print(d["world"], d["gamemode"])')"
}
rm -rf "${GAME_DIR:?}/saves/${WORLD:?}Gen" "${GAME_DIR:?}/saves/${WORLD:?}Flat"

# ---------------------------------------------------------------- 1 paint balls
section "row 1: paint balls fired by a matter cannon leave splotches; lumen paint lights"
pad 40 -4 62 28 100
c tp 52 104 24 >/dev/null; w 20
# Z AMMO: a cannon filled in a drive with AMMO, then moved into the player's hand.
loaded_cannon(){
  me_network 42 100 "$1" "ae2:matter_cannon[custom_data={internalCurrentPower:200000.0d}]"
  me_insert "$2" 8 || no "$2 goes into the cannon" "$(me_iface_items)"
  cmd "item replace entity @s hotbar.0 from block $ME_DRIVE container.0"; w 5; c select 1 >/dev/null
}
shoot(){ c look-at "$1" "$2" "$3" >/dev/null; w 3; c use-item >/dev/null; w 20; }
cmd "fill 48 100 10 56 104 10 minecraft:white_concrete"
loaded_cannon 0 ae2:red_paint_ball
check "the cannon in hand holds 8 red paint balls" "$(holding)" 'a:\[L;8L\],k:\["ae2:red_paint_ball'
c tp 52.5 100 13.5 >/dev/null; w 5
shoot 52.5 101.5 11.0
check "a red paint ball leaves a paint block on the face hit" "$(blockstate 52 101 11)" "^ae2:paint\[light_level=0"
check "its splotch is red and on the wall's side (side 2, colour 14)" "$(bdata 52 101 11)" "dots: \[B; 1b, [0-9-]*b, 114b\]"
shoot 51.8 101.2 11.0
shoot 53.3 102.1 11.0
check "each further shot paints where it hits" "$(blockstate 53 102 11)" "^ae2:paint"
check "the cannon used 3 of the 8 paint balls" "$(holding)" 'a:\[L;5L\]'
loaded_cannon 4 ae2:lime_lumen_paint_ball
c tp 54.5 100 13.5 >/dev/null; w 5
same "no block light before the lumen shot" "$(light_at 54 101 11)" 0
shoot 54.5 101.5 11.0
check "one lumen splotch: light_level=1" "$(blockstate 54 101 11)" "light_level=1"
eventually "one lumen splotch gives block light 12" 5 5 "^12$" light_at 54 101 11
shoot 54.5 101.2 11.0
check "two lumen splotches: light_level=2" "$(blockstate 54 101 11)" "light_level=2"
eventually "two lumen splotches give block light 15" 5 5 "^15$" light_at 54 101 11
view paint-splotches 53 101 14.5 53 101.5 11
cmd "setblock 53 102 10 minecraft:air"; w 10
same "removing the painted block removes its splotch" "$(blockstate 53 102 11)" "minecraft:air"

section "row 1: the colour applicator recolours cables and blocks, and its snowball cleans"
me_network 42 100 16 "ae2:color_applicator[custom_data={internalCurrentPower:20000.0d}]"
me_insert minecraft:red_dye 8 || no "red dye goes into the applicator" "$(me_iface_items)"
me_insert minecraft:snowball 8 || no "snowballs go into the applicator" "$(me_iface_items)"
cmd "item replace entity @s hotbar.0 from block $ME_DRIVE container.0"; w 5; c select 1 >/dev/null
cmd "setblock 50 100 22 ae2:fluix_glass_cable"
cmd 'setblock 52 100 22 ae2:cable_bus{cable:"ae2:fluix_smart_cable"}'
cmd "setblock 54 100 22 minecraft:white_wool"; w 20
paint_at(){ c tp "$1.5" 100 24.0 >/dev/null; w 5; shoot "$1.5" 100.5 22.5; }
paint_at 50; same "red dye turns a fluix glass cable red" "$(blockstate 50 100 22 | cut -d'[' -f1)" "ae2:red_glass_cable"
paint_at 52; check "red dye turns a cable bus's cable red" "$(bdata 52 100 22)" 'cable: "ae2:red_smart_cable"'
paint_at 54; same "red dye turns white wool red" "$(blockstate 54 100 22)" "minecraft:red_wool"
check "three uses took 3 dye and 300 AE" "$(holding)" 'a:\[L;5L,8L\].*internalCurrentPower:19700.0d'
view painted-cables-and-wool 52 101.5 26 52 100.5 22.5
c tp 56.5 100 24.0 >/dev/null; cmd "setblock 56 100 22 minecraft:stone"; w 10
c interact 56 100 22 --sneak >/dev/null; w 10
check "a sneaking use cycles the applicator to the snowball" "$(holding)" 'color:{count:1,id:"minecraft:snowball"}'
paint_at 52; check "the snowball takes the cable bus's colour off" "$(bdata 52 100 22)" 'cable: "ae2:fluix_smart_cable"'
c tp 52.5 100 13.5 >/dev/null; w 5
check "there is still paint on the wall" "$(blockstate 52 101 11)" "^ae2:paint"
shoot 52.5 101.8 11.0
same "the snowball cleans the splotch off the face used on" "$(blockstate 52 101 11)" "minecraft:air"

# ---------------------------------------------------------------- 3 cutting knife and name press
section "row 3: the cutting knife makes a name press, and the inscriber prints the name"
pad 64 -4 80 12 100
c tp 70.5 100 8.5 >/dev/null; w 10
cmd "clear @s"; cmd "gamemode survival"
hand ae2:certus_quartz_cutting_knife; cmd "item replace entity @s hotbar.1 with minecraft:iron_ingot 3"; w 5
c look 0 -80 >/dev/null; c use-item >/dev/null; w 15
check "using the knife opens its screen" "$(c screen)" "Quartz Cutting Knife"
c click-slot 1 >/dev/null; w 3; c click slot-100000 right >/dev/null; w 3; c click-slot 1 >/dev/null; w 5
c click slot-100001 >/dev/null; w 5
nocheck "with an ingot but no name the output gives nothing" "$(c menu | python3 -c 'import json, sys; print(json.load(sys.stdin).get("carried"))')" "name_press"
c type Sparky >/dev/null; w 10; shot knife-screen
c click slot-100001 >/dev/null; w 10
check "with a name typed the output gives a name press" "$(c menu | python3 -c 'import json, sys; print(json.load(sys.stdin).get("carried"))')" "ae2:name_press"
c click-slot 5 >/dev/null; w 5; c close >/dev/null; w 5
check "the press carries the typed name" "$(hotbar | grep '^5 ')" 'ae2:name_press 1 .*InscribeName:"Sparky"'
check "it took one iron ingot" "$(hotbar | grep '^1 ')" "minecraft:iron_ingot 2"
check "and wore the knife by one (Java: 50 uses)" "$(ae2say data get entity @s Inventory[0])" '"minecraft:damage": 1'
cmd "setblock 70 100 4 ae2:creative_energy_cell"; cmd "setblock 70 101 4 ae2:inscriber"; w 40
cmd "item replace block 70 101 4 container.0 from entity @s hotbar.5"
cmd "item replace block 70 101 4 container.1 with minecraft:diamond"
eventually "the inscriber gives a diamond named Sparky" 20 20 'custom_name": "Sparky"}, count: 1, Slot: 3b, id: "minecraft:diamond"' bdata 70 101 4
check "the name press stays in the inscriber" "$(bdata 70 101 4)" 'InscribeName: "Sparky"}}, count: 1, Slot: 0b'
cmd "gamemode creative"

# ---------------------------------------------------------------- 4 light detector and quartz fixture
section "row 4: the light detector's redstone follows the light"
pad 80 -4 96 12 100
c tp 86 104 9 >/dev/null; w 10
cmd "setblock 84 100 4 ae2:light_detector"; cmd "setblock 85 100 4 minecraft:redstone_wire"
wire(){ prop power 85 100 4; }
eventually "open sky by day: signal 9 (light 15 less 6)" 10 20 "^9$" wire
cmd "time set midnight"
eventually "open sky at midnight: signal 0" 10 20 "^0$" wire
cmd "time set day"
eventually "day again: signal 9" 10 20 "^9$" wire
cmd "fill 83 101 3 87 101 5 minecraft:stone"
for p in "83 100 4" "87 100 4" "84 100 3" "85 100 3" "86 100 3" "84 100 5" "85 100 5" "86 100 5"; do cmd "setblock $p minecraft:stone"; done
eventually "closed in a stone box by day: signal 0" 10 20 "^0$" wire
cmd "setblock 86 100 4 ae2:quartz_fixture"
eventually "a quartz fixture in the box lights it: signal 6 (14 two blocks away, less 6)" 10 20 "^6$" wire
same "the quartz fixture gives block light 14" "$(light_at 86 100 4)" 14

section "row 4: sparks (a powered growth accelerator is the control that the camera sees AE2's lightning)"
pad 0 0 16 16 100
spark_scene(){ cmd "fill 3 100 3 13 105 11 minecraft:air"; cmd "fill 3 100 6 13 105 6 minecraft:black_concrete"; }
spark_scene; w 20
N=$(spark_frames sparks-empty); echo "  frames with particles, nothing there: $N of 40"
same "control: an empty scene shows no particles" "$N" 0
cmd "setblock 8 101 8 ae2:growth_accelerator[facing=up]"; cmd "setblock 8 100 8 ae2:creative_energy_cell"; w 60
check "the growth accelerator is powered" "$(blockstate 8 101 8)" "powered=true"
N=$(spark_frames sparks-growth-accelerator); echo "  frames with particles, growth accelerator: $N of 40"
same "control: the powered growth accelerator's lightning is seen" "$(yes_if "$N > 0")" yes
spark_scene; cmd "setblock 8 100 8 minecraft:stone"; cmd "setblock 8 101 8 ae2:quartz_fixture"; w 40
check "the quartz fixture stands in the same place" "$(blockstate 8 101 8)" "^ae2:quartz_fixture"
N=$(spark_frames sparks-quartz-fixture); echo "  frames with particles, quartz fixture: $N of 40"
same "the quartz fixture throws sparks, as Java's animateTick does" "$(yes_if "$N > 0")" yes

# ---------------------------------------------------------------- 5 spatial anchor, with 7 chunklogger lines
section "rows 5 and 7: a spatial anchor keeps its network's chunks loaded; /ae2 chunklogger logs them"
# Z: a network at x 1000 whose cable reaches into the next chunk, and a hopper feeding a chest there.
anchor_site(){
  local x z=$1
  pad 996 $((z - 4)) 1020 $((z + 8)) 100
  me_network 1000 100 "$z"
  for x in $(seq 1001 1009); do cmd "setblock $x 100 $((z + 3)) ae2:fluix_glass_cable"; done
  cmd "setblock 1009 100 $((z + 5)) minecraft:chest"; cmd "setblock 1009 101 $((z + 5)) minecraft:hopper"
}
c tp 1004 106 1010 >/dev/null; w 20
anchor_site 1000
cmd "setblock 999 100 1000 ae2:spatial_anchor[facing=up]"; w 80
check "the anchor on the powered network is lit" "$(blockstate 999 100 1000)" "powered=true"
check "it holds the two chunks its network is in" "$(bdata 999 100 1000)" "chunks: \[L; [0-9]*L, [0-9]*L\]"
c tp 999.5 101 1002.5 >/dev/null; w 5; c interact 999 100 1000 >/dev/null; w 20; shot spatial-anchor-screen; c close >/dev/null
c tp 1004 106 1210 >/dev/null; w 20
anchor_site 1200
fill_hopper(){ local s; for s in 0 1 2 3 4; do cmd "item replace block 1009 101 $1 container.$s with minecraft:cobblestone 64"; done; }
c tp 1004 106 1010 >/dev/null; w 20
fill_hopper 1005
c tp 1004 106 1210 >/dev/null; w 20
fill_hopper 1205
B0=$(count_in 1009 100 1205)
c tp 1004 106 1010 >/dev/null; w 20
A0=$(count_in 1009 100 1005)
check "chunklogger turns on" "$(ae2say ae2 chunklogger)" "."
cmd "forceload remove all"
cmd "gamemode spectator"; c tp 3000 120 3000 >/dev/null; w 600
check "far away: the anchored network's own chunk (62 62) is loaded" "$(ae2say execute if loaded 1000 100 1000)" "passed"
check "far away: the anchored network's second chunk (63 62) is loaded" "$(ae2say execute if loaded 1009 100 1005)" "passed"
check "far away: the control network without an anchor (63 75) is not loaded" "$(ae2say execute if loaded 1009 100 1205)" "failed"
c tp 1004 106 1010 >/dev/null; w 5
A1=$(count_in 1009 100 1005)
c tp 1004 106 1210 >/dev/null; c --timeout 120 wait-ready >/dev/null; w 2
B1=$(count_in 1009 100 1205)
echo "  hopper moved while away: anchored $((A1 - A0)) items, control $((B1 - B0)) items (one per 8 ticks; away 600 ticks)"
same "the anchored chunk kept ticking while away" "$(yes_if "$A1 - $A0 >= 60")" yes
same "the control chunk stopped" "$(yes_if "$B1 - $B0 < $A1 - $A0 - 30")" yes
LOGGED=$(grep -aE '\[AE2\] (Loaded|Unloaded) chunk' "$GAMELOG")
echo "  chunklogger: $(echo "$LOGGED" | wc -l) lines; for the control chunk and the anchored ones:"
echo "$LOGGED" | grep -E 'chunk (63 75|62 62|63 62) in minecraft:overworld' | sed 's/^/    /'
check "chunklogger logged the control chunk unloading" "$LOGGED" "Unloaded chunk 63 75 in minecraft:overworld"
check "chunklogger logged it loading again" "$LOGGED" "\[AE2\] Loaded chunk 63 75 in minecraft:overworld"
nocheck "chunklogger never saw the anchored chunk 63 62 unload" "$LOGGED" "Unloaded chunk 63 62 in minecraft:overworld"
c tp 1004 106 1010 >/dev/null; w 20
cmd "setblock 999 100 1000 minecraft:air"; w 40
c tp 3000 120 3000 >/dev/null; w 600
check "with the anchor broken, the same chunk unloads" "$(ae2say execute if loaded 1009 100 1005)" "failed"
check "chunklogger turns off" "$(ae2say ae2 chunklogger)" "."
cmd "gamemode creative"

# ---------------------------------------------------------------- 7 spatial commands, 6 AE2's own triggers
section "row 6: AE2's own advancement triggers (8 channels in use, a spatial transition)"
cmd "advancement revoke @s everything"
check "network_apprentice is not earned yet" "$(has_adv network1)" "failed"
check "spatial_explorer is not earned yet" "$(has_adv spatial_explorer)" "failed"
pad 196 192 220 216 100
c tp 206 106 212 >/dev/null; w 20
for x in 212 213 214 215 216 217; do cmd "setblock $x 100 212 ae2:fluix_smart_cable"; done
cmd "setblock 211 100 212 ae2:controller"; cmd "setblock 210 100 212 ae2:creative_energy_cell"
for x in 213 214 215 216; do cmd "setblock $x 100 211 ae2:interface"; cmd "setblock $x 100 213 ae2:interface"; done
eventually "a network using 8 channels earns Network Apprentice" 20 20 "passed" has_adv network1

section "row 7: a real spatial plot, then /ae2 spatial, info, tp, tpback and givecell"
check "before any transition there are no plots" "$(typed ae2 spatial)" "no spatial I/O plots"
PORT="200 100 200"
cmd "setblock $PORT ae2:spatial_io_port"; cmd "setblock 201 100 200 ae2:creative_energy_cell"
for i in 1 2 3; do
  cmd "setblock $((201 + i)) 100 200 ae2:spatial_pylon"; cmd "setblock 201 $((100 + i)) 200 ae2:spatial_pylon"; cmd "setblock 201 100 $((200 + i)) ae2:spatial_pylon"
done
cmd "setblock 202 101 201 minecraft:diamond_block"; cmd "setblock 202 102 201 minecraft:gold_block"
cmd "setblock 203 101 202 minecraft:chest"; cmd "item replace block 203 101 202 container.0 with minecraft:emerald 17"
cmd "item replace block $PORT container.0 with ae2:spatial_storage_cell_2"; w 80
view spatial-before 207 104 207 202 101 201
c tp 206 106 212 >/dev/null; w 10
pulse(){ cmd "setblock 200 101 200 minecraft:redstone_block"; w 20; cmd "setblock 200 101 200 minecraft:air"; w 100; }
pulse
same "the transition took the diamond block out of the pylon volume" "$(blockstate 202 101 201)" "minecraft:air"
same "and the chest" "$(blockstate 203 101 202)" "minecraft:air"
check "the cell moved to the output slot" "$(bdata $PORT)" 'count: 1, Slot: 1b, id: "ae2:spatial_storage_cell_2"'
check "holding plot 1" "$(bdata $PORT)" '"ae2:plot_id": 1'
view spatial-after 207 104 207 202 101 201
c tp 206 106 212 >/dev/null; w 10
eventually "the spatial transition earns Spatial Explorer" 10 10 "passed" has_adv spatial_explorer
LIST=$(typed ae2 spatial); echo "$LIST" | tail -n 20 | grep -i plot | head -3 | sed 's/^/    /'
check "/ae2 spatial lists plot #1" "$LIST" "#1"
INFO=$(typed ae2 spatial info 1); echo "$INFO" | head -12 | sed 's/^/    /'
check "info: the size" "$INFO" "2x2x2"
check "info: the origin in the spatial level" "$INFO" "8,64,8"
check "info: the region file" "$INFO" "r.0.0.mca"
check "info: the source box" "$INFO" "202,101,201"
shot spatial-info
check "info on a plot never given out is refused" "$(typed ae2 spatial info 99)" "99"
cmd "gamemode creative"
typed ae2 spatial tp 1 >/dev/null; c --timeout 120 wait-ready >/dev/null; w 40
same "tp: the player is in the spatial level" "$(dimension)" "ae2:spatial_storage"
echo "  tp put the player at $(position)"
check "tp: at the plot's origin" "$(position)" "^[89] 6[45] [89]$"
same "the plot holds the diamond block" "$(blockstate 8 64 8)" "minecraft:diamond_block"
same "and the gold block" "$(blockstate 8 65 8)" "minecraft:gold_block"
check "and the chest" "$(blockstate 9 64 9)" "^minecraft:chest"
same "with its 17 emeralds" "$(count_in 9 64 9)" 17
c look-at 8.5 64.5 8.5 >/dev/null; w 20; shot spatial-in-plot
typed ae2 spatial tpback >/dev/null; c --timeout 120 wait-ready >/dev/null; w 40
same "tpback: the player is in the overworld again" "$(dimension)" "minecraft:overworld"
echo "  tpback put the player at $(position)"
check "tpback: at the source of the transition" "$(position)" "^20[23] 10[0-3] 20[12]$"
cmd "clear @s"
typed ae2 spatial givecell 1 >/dev/null; w 10
check "givecell: a 2x2x2 cell holding plot 1" "$(hotbar)" 'ae2:spatial_storage_cell_2 1 .*"ae2:plot_id":1,"ae2:spatial_size":\[I;2,2,2\]'
c tp 206 106 212 >/dev/null; w 20
cmd "item replace block $PORT container.1 with minecraft:air"
cmd "item replace block $PORT container.0 from entity @s hotbar.0"; w 20
pulse
same "the given cell brings the diamond block back" "$(blockstate 202 101 201)" "minecraft:diamond_block"
same "and the chest's 17 emeralds" "$(count_in 203 101 202)" 17

# ---------------------------------------------------------------- 8 developer commands
section "row 8: test commands exist only with unsupportedDeveloperTools"
ae2_config general unsupportedDeveloperTools false; ae2say ae2 reloadconfig >/dev/null; w 20
check "off: setuptestworld is not a command" "$(typed ae2 setuptestworld)" "Unknown or incomplete command\|Incorrect argument"
ae2_config general unsupportedDeveloperTools true; ae2say ae2 reloadconfig >/dev/null; w 20
check "on: setuptestworld refuses a world that is not superflat" "$(typed ae2 setuptestworld)" "NotInSuperflat\|uperflat\|super flat"

# ---------------------------------------------------------------- 2 meteorites, 6 pickup advancements
section "row 2: meteorites generate in a new default world (a game started without --test-terrain)"
eval "$(declare -f kit_launch | sed 's/^kit_launch /gen_launch /; s/--test-terrain//')"
kit_shutdown
WORLD="${WORLD}Gen" gen_launch --seed 12345
# STRUCTURE: /locate's answer line, waited for (the search takes a while).
locate(){
  local out _
  c chat "/clear @s" >/dev/null; c chat "/locate structure $1" >/dev/null
  for _ in $(seq 1 60); do
    w 20; out=$(chat | grep -F -m1 "$1"); [ -n "$out" ] && break
  done
  echo "$out"
}
check "control: /locate finds a vanilla village in this world" "$(locate '#minecraft:village')" "blocks away"
LOCATE=$(locate ae2:meteorite)
echo "$LOCATE" | grep -i meteorite | head -1 | sed 's/^/    /'
read -r MX MZ <<< "$(echo "$LOCATE" | python3 -c 'import re, sys; m = re.search(r"\[(-?\d+), ?~, ?(-?\d+)\]|(-?\d+), ~, (-?\d+)", sys.stdin.read()); g = [v for v in m.groups() if v] if m else []; print(*g)')"
check "/locate finds an ae2:meteorite" "${MX:-none} ${MZ:-none}" "^-\?[0-9]* -\?[0-9]*$"
cmd "gamemode spectator"; c tp "${MX:-0}" 90 "${MZ:-0}" >/dev/null; c --timeout 200 wait-ready >/dev/null; w 100
find_cube(){ c find-block ae2:mysterious_cube 64; }
FOUND=$(find_cube)
read -r CX CY CZ <<< "$(echo "$FOUND" | python3 -c '
import json, sys
d = json.load(sys.stdin)
hits = d.get("blocks") or d.get("matches") or d.get("nearest") or d.get("found") or []
if hits:
    h = hits[0]
    print(*(h.get("pos") if isinstance(h, dict) else h))')"
echo "  find-block: $(echo "$FOUND" | head -c 300)"
check "the generated meteorite holds a mysterious cube" "${CX:-none} ${CY:-none} ${CZ:-none}" "^-\?[0-9]* -\?[0-9]* -\?[0-9]*$"
SKY=$(c find-block ae2:sky_stone_block 32 | python3 -c 'import json, sys; print(json.load(sys.stdin).get("count", 0))')
echo "  sky stone blocks within 32: $SKY"
same "with sky stone around it" "$(yes_if "$SKY > 50")" yes
c tp $((CX + 20)) $((CY + 25)) $((CZ + 20)) >/dev/null; w 40; c look-at "$CX" "$CY" "$CZ" >/dev/null; c key f1 tap >/dev/null; w 60; shot meteorite; c key f1 tap >/dev/null

section "row 2: the meteorite compass"
eventually "the cube is on the compass's list" 10 20 "minecraft:overworld $CX $CY $CZ" cat "$GAME_DIR/saves/${WORLD}Gen/data/ae2_compass.txt"
cmd "gamemode creative"; cmd "clear @s"
c tp $((CX + 80)) 150 "$CZ" >/dev/null; c --timeout 200 wait-ready >/dev/null
hand ae2:meteorite_compass; c key space tap >/dev/null; w 2; c key space tap >/dev/null; w 40
# YAW OUT: the compass's slot in the inventory screen (opaque behind it) while facing YAW.
icon(){
  local tmp box
  tmp=$(mktemp --suffix=.png); c look "$1" 0 >/dev/null; w 20; c open-inventory >/dev/null; w 10
  box=$(c ui | python3 -c 'import json, sys; print(*next([int(v * 3) for v in w["bounds"]] for w in json.load(sys.stdin)["widgets"] if w["id"] == "slot-0"))')
  c screenshot "$tmp" >/dev/null
  [ -n "${3:-}" ] && shot "$3"
  python3 -c 'import sys; from PIL import Image; x, y, w, h = map(int, sys.argv[3].split()); Image.open(sys.argv[1]).crop((x, y, x + w, y + h)).convert("RGB").save(sys.argv[2])' "$tmp" "$2" "$box"
  c close >/dev/null; w 5; rm -f "$tmp"
}
differ(){ python3 -c 'import sys; from PIL import Image, ImageChops; a, b = (Image.open(f) for f in sys.argv[1:]); print("differs" if ImageChops.difference(a, b).getbbox() else "same")' "$1" "$2"; }
ICONS=$(mktemp -d)
icon 90 "$ICONS/to.png" compass-facing-meteorite
icon 90 "$ICONS/to2.png"
icon -90 "$ICONS/away.png" compass-facing-away
same "the needle holds still while the player does" "$(differ "$ICONS/to.png" "$ICONS/to2.png")" same
same "the needle turns when the player turns around" "$(differ "$ICONS/to.png" "$ICONS/away.png")" differs
rm -rf "$ICONS"

section "rows 2 and 6: breaking the cube drops the four presses, and picking them up earns Presses"
cmd "advancement revoke @s everything"; cmd "clear @s"
check "Presses is not earned yet" "$(has_adv presses)" "failed"
check "the root advancement is not earned yet" "$(has_adv root)" "failed"
cmd "fill $((CX - 1)) $((CY + 1)) $((CZ - 1)) $((CX + 1)) $((CY + 3)) $((CZ + 3)) minecraft:air"
cmd "fill $((CX - 1)) $((CY - 1)) $((CZ + 1)) $((CX + 1)) $((CY - 1)) $((CZ + 3)) minecraft:stone"
cmd "fill $((CX - 1)) $CY $((CZ + 1)) $((CX + 1)) $CY $((CZ + 3)) minecraft:air"
c tp "$CX.5" "$CY" "$((CZ + 2)).5" >/dev/null; w 20
cmd "gamemode survival"; cmd "give @s minecraft:copper_ingot"
eventually "a copper ingot earns the AE2 root advancement" 10 10 "passed" has_adv root
hand minecraft:diamond_pickaxe
same "the cube is there before mining" "$(blockstate "$CX" "$CY" "$CZ")" "ae2:mysterious_cube"
c --timeout 120 break "$CX" "$CY" "$CZ" >/dev/null; w 10; c collect 8 >/dev/null; w 20
HAVE=$(carried_items); echo "  inventory after mining and collecting: $HAVE"
for p in calculation_processor_press engineering_processor_press logic_processor_press silicon_press; do
  check "the cube dropped a $p" "$HAVE" "ae2:$p""x1"
done
eventually "picking up a press earns Presses" 10 10 "passed" has_adv presses
cmd "give @s ae2:charger"
eventually "getting a charger earns the Charger advancement" 10 10 "passed" has_adv charger
check "an advancement not triggered stays unearned (controller)" "$(has_adv controller)" "failed"
w 40
same "the mined cube leaves the compass's list" "$(grep -c "^minecraft:overworld $CX $CY $CZ\$" "$GAME_DIR/saves/${WORLD}Gen/data/ae2_compass.txt")" 0

section "row 8: /ae2 testmeteorites, /ae2 compass and the debug meteorite placer"
cmd "gamemode creative"; cmd "clear @s"
c tp "$CX" $((CY + 10)) "$CZ" >/dev/null; w 20
TM=$(typed ae2 testmeteorites 500); echo "$TM" | grep -i meteorite | head -3 | sed 's/^/    /'
check "testmeteorites reports the generated meteorite" "$TM" "Meteorite at .*radius"
check "compass reports each section of the chunk" "$(typed ae2 compass)" "CompassTestSection\|Section"
PX=$((CX + 120)); PZ=$CZ
cmd "gamemode spectator"; c tp "$PX" 200 "$PZ" >/dev/null; c --timeout 200 wait-ready >/dev/null; w 40
cmd "execute positioned $PX 0 $PZ positioned over motion_blocking_no_leaves run tp @s ~0.5 ~ ~0.5"; cmd "gamemode creative"; w 20
echo "  placer used from $(position)"
hand ae2:debug_meteorite_placer
c look 0 55 >/dev/null; w 5; c use-item >/dev/null; w 60
chat | grep -i -E "meteor|radius" | head -3 | sed 's/^/    /'
PLACED=$(c find-block ae2:sky_stone_block 32 | python3 -c 'import json, sys; print(json.load(sys.stdin).get("count", 0))')
echo "  sky stone blocks within 32 of the placer's spot: $PLACED"
same "the debug meteorite placer builds a meteorite" "$(yes_if "$PLACED > 20")" yes

section "row 8: /ae2 setuptestworld in a superflat world"
new_world "${WORLD}Flat" flat 1
same "the superflat world is open" "$(c state | python3 -c 'import json, sys; print(json.load(sys.stdin)["world"])')" "${WORLD}Flat"
OUT=$(typed ae2 setuptestworld ae2:inscriber); w 40
check "setuptestworld ae2:inscriber completes" "$(chat)" "TestWorldSetupComplete\|setup completed\|Setup complete\|complete"
nocheck "without a failure message" "$(chat)" "TestWorldSetupFailed\|Failed"
have_blocks(){ c find-block "$1" 64 | python3 -c 'import json, sys; print(json.load(sys.stdin).get("count", 0))'; }
INSCRIBERS=$(have_blocks ae2:inscriber); echo "  inscribers within 64: $INSCRIBERS"
same "the inscriber plot has its inscribers" "$(yes_if "$INSCRIBERS >= 9")" yes
check "the player was given a colour applicator" "$(carried_items)" "ae2:color_applicator"
view testplot-inscriber $(position | awk '{print $1+10, $2+14, $3-6, $1, $2, $3+8}')
OUT=$(typed ae2 setuptestworld ae2:no_such_plot)
check "an unknown plot id is refused" "$OUT" "no_such_plot"
cmd "gamemode creative"
typed ae2 setuptestworld >/dev/null; w 200; c --timeout 200 wait-ready >/dev/null
check "setuptestworld with every plot completes" "$(chat)" "TestWorldSetupComplete\|setup completed\|Setup complete\|complete"
c tp 30 -45 30 >/dev/null; c --timeout 200 wait-ready >/dev/null; w 40
for b in ae2:controller ae2:quantum_link ae2:inscriber ae2:64k_crafting_storage ae2:spatial_pylon minecraft:oak_sign; do
  n=$(have_blocks "$b"); echo "  $b within 64: $n"
  same "all plots: $b is there" "$(yes_if "$n > 0")" yes
done
view testplots-all $(position | awk '{print $1+25, $2+30, $3-15, $1, $2, $3+20}')
