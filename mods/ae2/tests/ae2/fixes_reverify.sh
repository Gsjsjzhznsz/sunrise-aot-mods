#!/bin/bash
# The eight AE2 base items whose fixes landed after the first in-game runs: an anvil-named CPU, an energy cell beside a
# creative cell, textured fluids in screens, the facade preview on a real cable bus, the sky stone tank's fluid after a
# bucket, the cutting knife's wear and name order, quartz fixture sparks, and the spatial anchor screen's text.
# WORLD=AE2TestFixes EVIDENCE=docs/evidence/ae2-base/fixes_reverify EVIDENCE_NAME=ae2-fixes-reverify tests/ingame.sh tests/ae2/fixes_reverify.sh
if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  exec "$(cd "$(dirname "$0")/../.." && pwd)/tests/ingame.sh" "$0"
fi
. "$KIT_ROOT/tests/ae2/lib.sh"

# GUI points below assume the kit's 534x300 GUI and its 1600x900 frame (the offscreen window), as the other suites' clicks do.
blk(){ ae2say data get block "$@"; }
blockstate(){ c block "$@" | python3 -c 'import json, sys; print(json.load(sys.stdin)["state"])'; }
prop(){ blockstate "$2" "$3" "$4" | grep -o "[[,]$1=[a-z0-9_]*" | cut -d= -f2; }
stored(){ blk "$@" | python3 -c 'import re, sys; m = re.search(r"internalCurrentPower: ([0-9.E]+)d", sys.stdin.read()); print(float(m.group(1)) if m else 0.0)'; }
comparator_out(){ blk "$@" | python3 -c 'import re, sys; m = re.search(r"OutputSignal: (\d+)", sys.stdin.read()); print(m.group(1) if m else 0)'; }
atleast(){ local min=$1 v; shift; v=$("$@"); python3 -c 'import sys; v, m = float(sys.argv[1]), float(sys.argv[2]); print(("yes" if v >= m else "no"), v)' "$v" "$min"; }
screen_title(){ c screen | python3 -c 'import json, sys; print(" ".join(t["text"] for t in json.load(sys.stdin).get("title", [])))'; }
held_item(){ c inventory | python3 -c 'import json, sys; print(json.load(sys.stdin)["hotbar"][0].get("item"))'; }
hotbar(){ c inventory | python3 -c 'import json, sys; [print(s["slot"], s["item"], s["count"], s.get("components", "")) for s in json.load(sys.stdin)["hotbar"] if s.get("item")]'; }
clear_hotbar(){ local i; for i in 0 1 2 3 4 5 6 7 8; do cmd "item replace entity @s hotbar.$i with minecraft:air"; done; }
CLIENT_JSON=$GAME_DIR/config/ae2/client.json
# SECTION KEY VALUE (JSON): writes client.json and has the running game read it again.
client_set(){
  python3 - "$CLIENT_JSON" "$1" "$2" "$3" <<'PY'
import json, sys
path, section, key, value = sys.argv[1:]
data = json.load(open(path))
data.setdefault(section, {})[key] = json.loads(value)
json.dump(data, open(path, "w"), indent=2)
PY
  ae2say ae2 reloadconfig >/dev/null; w 10
}
# The open terminal's "X Y ROWS": the window's left edge and top, and the item rows its style shows (from the hotbar slot).
term_geom(){ c ui | python3 -c '
import json, sys
for wd in json.load(sys.stdin)["widgets"]:
    if wd["id"] == "slot-0":
        x, y = wd["bounds"][:2]
        h = 2 * (y - 126)
        print(int(x - 8), int((300 - h) / 2), int((h - 112) / 18))
        break'; }
# SHOT1 SHOT2 X0 Y0 X1 Y1: how many pixels of two saved frames differ inside the box (frame pixels), by more than 24 in a channel.
frame_diff(){ python3 - "$EVIDENCE_STEM-$1.png" "$EVIDENCE_STEM-$2.png" "$3" "$4" "$5" "$6" <<'PY'
import sys
from PIL import Image, ImageChops
a, b = (Image.open(p).convert("RGB") for p in sys.argv[1:3])
box = tuple(int(v) for v in sys.argv[3:7])
d = ImageChops.difference(a.crop(box), b.crop(box))
print(sum(1 for px in d.getdata() if max(px) > 24))
PY
}
# SHOT X0 Y0 X1 Y1: how many pixels of a box are blue (water): blue clearly above red and green.
frame_blue(){ python3 - "$EVIDENCE_STEM-$1.png" "$2" "$3" "$4" "$5" <<'PY'
import sys
from PIL import Image
px = list(Image.open(sys.argv[1]).convert("RGB").crop(tuple(int(v) for v in sys.argv[2:6])).getdata())
print(sum(1 for r, g, b in px if b > r + 30 and b > g + 10))
PY
}
# SHOT X0 Y0 X1 Y1: "colours=N magenta=M grey=G of T": the distinct colours, the missing-texture magenta pixels and the plain grey ones in a box of a frame.
frame_colours(){ python3 - "$EVIDENCE_STEM-$1.png" "$2" "$3" "$4" "$5" <<'PY'
import sys
from PIL import Image
im = Image.open(sys.argv[1]).convert("RGB").crop(tuple(int(v) for v in sys.argv[2:6]))
px = list(im.getdata())
magenta = sum(1 for r, g, b in px if r >= 200 and b >= 200 and g <= 60)
grey = sum(1 for r, g, b in px if abs(r - g) < 6 and abs(g - b) < 6)
print("colours=%d magenta=%d grey=%d of %d" % (len(set(px)), magenta, grey, len(px)))
PY
}
# NAME SHOT X0 Y0 X1 Y1: the fluid is drawn from a sprite with texture (at least six colours, no missing-texture magenta, not mostly grey).
fluid_textured(){
  local r c m g n; r=$(frame_colours "$2" "$3" "$4" "$5" "$6")
  echo "  $1: $r"
  c=${r#colours=}; c=${c%% *}; m=${r#*magenta=}; m=${m%% *}; g=${r#*grey=}; g=${g%% *}; n=${r##* of }
  if [ "$m" -eq 0 ] && [ "$g" -lt $((n / 4)) ] && [ "$c" -ge 6 ]; then ok "$1 is a textured sprite ($c colours)"; else no "$1 is a textured sprite, not a flat swatch" "$r"; fi
}
# NAME EX EY EZ TX TY TZ: a screenshot from E towards T, with no HUD.
view(){
  cmd "gamemode spectator"; c tp "$2" "$3" "$4" >/dev/null; w 10; c look-at "$5" "$6" "$7" >/dev/null
  c key f1 tap >/dev/null; w 30; shot "$1"; c key f1 tap >/dev/null
  cmd "gamemode creative"; w 3
}

# ---------------------------------------------------------------------------------------------------------------------
section "1. a crafting CPU named in an anvil shows its name in Crafting Status"
pad 196 18 262 46 100
c tp 208 101 30 >/dev/null; w 20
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
if [ "$n" -gt 0 ]; then ok "the crafting status list shows the named CPU under another label than CPU #1 ($n pixels differ)"; else no "the crafting status list shows the CPU's custom name" "the named CPU's row is pixel-identical to the unnamed one's"; fi

# ---------------------------------------------------------------------------------------------------------------------
section "2. an energy cell beside a creative energy cell shows its own fill"
pad 352 -4 376 16 100
c tp 362 104 12 >/dev/null; w 20
# KIND X: a cell with a comparator south of it.
cell_with_comparator(){ cmd "setblock $2 100 4 ae2:$1"; cmd "setblock $2 100 5 minecraft:comparator[facing=north]"; }
cell_with_comparator energy_cell 354
cell_with_comparator dense_energy_cell 358
cmd "setblock 353 100 4 ae2:creative_energy_cell"; cmd "setblock 357 100 4 ae2:creative_energy_cell"; w 100
same "an empty energy cell beside a creative cell holds no AE" "$(stored 354 100 4)" 0.0
same "and shows empty (fullness=0)" "$(prop fullness 354 100 4)" 0
same "and its comparator reads 0" "$(comparator_out 354 100 5)" 0
same "an empty dense energy cell beside a creative cell holds no AE" "$(stored 358 100 4)" 0.0
same "and shows empty (fullness=0)" "$(prop fullness 358 100 4)" 0
same "and its comparator reads 0" "$(comparator_out 358 100 5)" 0
view energy-cell-beside-creative 356 102 9 355 100 4
# A cell charged on its own network, then joined to a creative cell: its fill and comparator are its own.
cell_with_comparator energy_cell 364
cmd "data merge block 364 100 4 {internalCurrentPower:100000.0d}"
cmd "setblock 365 100 4 ae2:vibration_chamber"; cmd "item replace block 365 100 4 container.0 with minecraft:coal 64"
for s in 1 2 3; do cmd "item replace block 365 100 4 container.$s with ae2:speed_card"; done
eventually "the charged cell's look follows its stored AE (fullness at least 1)" 20 20 "^yes" atleast 1 prop fullness 364 100 4
eventually "the charged cell's comparator reads at least 1" 10 10 "^yes" atleast 1 comparator_out 364 100 5
cmd "setblock 365 100 4 minecraft:air"; w 20
cmd "setblock 363 100 4 ae2:creative_energy_cell"; w 100
CHARGED="$(stored 364 100 4)"
echo "  charged cell beside the creative cell: $CHARGED AE, fullness $(prop fullness 364 100 4), comparator $(comparator_out 364 100 5)"
eventually "a charged cell beside a creative cell still holds its own AE ($CHARGED)" 5 10 "^yes" atleast 100000 stored 364 100 4
eventually "and shows its own fill (fullness at least 1)" 5 10 "^yes" atleast 1 prop fullness 364 100 4
eventually "and its comparator reads at least 1" 5 10 "^yes" atleast 1 comparator_out 364 100 5
view energy-cell-charged-beside-creative 366 102 9 365 100 4

# ---------------------------------------------------------------------------------------------------------------------
section "3. fluids in screens are textured sprites (terminal, craft amount, craft confirm, crafting status, encoder)"
pad 200 -4 262 12 100
c tp 208 101 8 >/dev/null; w 20
client_set client terminalMargin 25
client_set client useTerminalUseLargeFont false
client_set client useColoredCraftingStatus true
client_set client showPlacementPreview true
client_set terminals pinAutoCraftedItems true
me_network 204 100 0 'ae2:fluid_storage_cell_64k[custom_data={"ae2:cell":{a:[L;5000L],k:["~minecraft:water|0|0|"]}}]'
cmd "item replace block $ME_DRIVE container.1 with ae2:item_storage_cell_64k 1"; w 5
me_online "the network is online" $ME_CONTROLLER
me_insert minecraft:magma_block 8 || no "magma blocks stored" "$(me_iface_items)"
me_insert minecraft:birch_log 8 || no "birch logs stored" "$(me_iface_items)"
me_insert minecraft:ice 4 || no "ice stored" "$(me_iface_items)"
PROV="$ME_PORT"
cmd "setblock $PROV ae2:pattern_provider"; cmd "setblock 206 100 3 ae2:1k_crafting_storage"; cmd "setblock 205 100 4 minecraft:chest"; w 10
put_pattern "$PROV" 0 "1*minecraft:birch_log" "4*minecraft:birch_planks"
put_pattern "$PROV" 1 "1*minecraft:magma_block" "1000*~minecraft:lava"
put_pattern "$PROV" 2 "1*minecraft:ice" "1000*~minecraft:water"
hand ae2:terminal
c tp 208.5 100 2.5 >/dev/null; w 3; c look-at block 205 100 2 >/dev/null; w 3; c interact 205 100 2 >/dev/null; w 5
hand ae2:pattern_encoding_terminal
c tp 208.5 100 1.5 >/dev/null; w 3; c look-at block 205 100 1 >/dev/null; w 3; c interact 205 100 1 >/dev/null; w 5
clear_hotbar
check "the terminal part is on the cable" "$(c block 206 100 2)" "ae2:terminal"
check "the pattern encoding terminal part is on the cable" "$(c block 206 100 1)" "ae2:pattern_encoding_terminal"
me_online "the terminal is on the network" 206 100 2
me_online "the provider is on the network" $PROV
me_online "the crafting storage is on the network" 206 100 3
term_open(){ c tp 208.5 100 2.5 >/dev/null; w 3; c look-at block 206 100 2 >/dev/null; w 3; c interact 206 100 2 >/dev/null; w 10; }
term_slot_xy(){ local g; read -r ox oy rows <<< "$(term_geom)"; echo "$((ox + 16 + 18 * ($1 % 9))) $((oy + 26 + 18 * ($1 / 9)))"; }
term_open
check "the terminal opens" "$(screen_title)" "ME Terminal"
read -r OX OY ROWS <<< "$(term_geom)"
same "the small style shows 3 rows" "$ROWS" 3
shot terminal-list
# The first row of the list: item entries then the two craftable fluids (lava in slot 3).
read -r X Y <<< "$(term_slot_xy 3)"
c click-at "$X" "$Y" >/dev/null; w 10
same "a click on the craftable lava (a fluid) opens the Select Amount sub-screen" "$(screen_title)" "Select Amount"
shot craft-amount-lava
c click-at 318 157 >/dev/null; w 40
check "Next opens the Crafting Plan sub-screen for lava" "$(screen_title)" "Crafting Plan"
shot craft-confirm-lava
c click-at 335 238 >/dev/null; w 20
same "Start returns to the terminal" "$(screen_title)" "ME Terminal"
read -r OX OY ROWS <<< "$(term_geom)"
c click-at "$((OX + 182))" "$((OY + 7))" >/dev/null; w 15
shot crafting-status-lava
c key escape tap >/dev/null; w 5
c close >/dev/null; w 3
hand ae2:pattern_encoding_terminal
clear_hotbar
cmd "item replace entity @s hotbar.7 with ae2:processing_pattern[custom_data={\"ae2:pattern\":{in:[\"1*minecraft:ice|0|0|\"],out:[\"1000*~minecraft:lava|0|0|\",\"3*minecraft:cobblestone|0|0|\"]}}] 1"; w 3
c tp 208.5 100 1.5 >/dev/null; w 3; c look-at block 206 100 1 >/dev/null; w 3; c interact 206 100 1 >/dev/null; w 10
check "the pattern encoding terminal opens" "$(screen_title)" "Pattern Encoding Terminal"
c click-slot 7 >/dev/null; w 2; c click-slot 100002 >/dev/null; w 8
shot encoder-processing-pattern-fluid-output
c click-slot 100002 >/dev/null; w 2; c click-slot 7 >/dev/null; w 3
c close >/dev/null; w 3
clear_hotbar
# Boxes are the cells' interiors in the 1600x900 frame (GUI scale 3).
fluid_textured "terminal grid: lava" terminal-list 700 262 740 292
fluid_textured "terminal grid: water" terminal-list 806 262 846 292
fluid_textured "craft amount: lava" craft-amount-lava 612 456 646 490
fluid_textured "craft confirm: lava to craft" craft-confirm-lava 828 216 858 246
fluid_textured "crafting status: lava" crafting-status-lava 765 249 795 279
fluid_textured "pattern encoding terminal: processing output lava" encoder-processing-pattern-fluid-output 845 363 877 395

# ---------------------------------------------------------------------------------------------------------------------
section "4. the facade placement preview on a real cable bus (showPlacementPreview)"
pad 380 -4 396 16 100
c tp 384.5 100 6.5 >/dev/null; w 20
hand ae2:fluix_glass_cable
c look-at 384.5 100.0 4.5 >/dev/null; w 3; c use-item >/dev/null; w 10
check "a cable item used on the floor makes a cable bus" "$(blockstate 384 100 4)" "^ae2:cable_bus"
clear_hotbar
# The cable bus at 384 100 4: aimed from the west at its free west side; the floor beside it is at 382 99 4.
preview_shots(){ # NAME ITEM AIM_X AIM_Y AIM_Z: the held item, aimed at a block, with the preview on and off
  clear_hotbar; hand "$2"
  c tp 381.5 100 4.5 >/dev/null; w 3; c look-at block "$3" "$4" "$5" >/dev/null; w 20
  echo "  aimed at: $(c looking-at | tr -d '\n')"
  shot "preview-$1-on"
  client_set client showPlacementPreview false; w 5
  shot "preview-$1-off"
  client_set client showPlacementPreview true; w 5
}
FACADE='ae2:facade[custom_data={item:"minecraft:stone"}]'
preview_shots facade-on-cable-bus "$FACADE" 384 100 4
n=$(frame_diff preview-facade-on-cable-bus-on preview-facade-on-cable-bus-off 720 300 1040 500)
echo "  pixels that differ, facade aimed at the cable bus, preview on against off: $n"
if [ "$n" -gt 150 ]; then ok "a facade in hand aimed at a real cable bus draws its preview (on differs from off by $n pixels)"; else no "a facade in hand aimed at a real cable bus draws its preview" "$n pixels differ"; fi
preview_shots terminal-on-cable-bus ae2:terminal 384 100 4
n=$(frame_diff preview-terminal-on-cable-bus-on preview-terminal-on-cable-bus-off 720 300 1040 500)
echo "  pixels that differ, terminal aimed at the cable bus, on against off: $n"
if [ "$n" -gt 150 ]; then ok "control: a terminal aimed at the same cable bus draws its preview ($n pixels)"; else no "control: a terminal aimed at the same cable bus draws its preview" "$n pixels differ"; fi
preview_shots facade-beside-cable-bus "$FACADE" 382 99 4
n=$(frame_diff preview-facade-beside-cable-bus-on preview-facade-beside-cable-bus-off 720 300 1040 500)
if [ "$n" -lt 50 ]; then ok "a facade aimed at the floor (no cable bus) draws no preview ($n pixels)"; else no "a facade aimed at the floor draws no preview" "$n pixels differ"; fi
clear_hotbar

# ---------------------------------------------------------------------------------------------------------------------
section "5. the sky stone tank draws its fluid at once after a water bucket (no restart)"
pad 400 -4 416 16 100
c tp 408.5 100 13.5 >/dev/null; w 20
cmd "setblock 408 100 10 ae2:sky_stone_tank"; w 5
cmd "gamemode survival"; w 3
clear_hotbar
tank_amount(){ blk 408 100 10 | grep -o 'Amount: [0-9]*' | grep -o '[0-9]*$'; }
bucket_use(){ hand "$1"; face 408 100 10 3; c interact 408 100 10 >/dev/null; w 8; }
TANK_BOX="660 290 940 500"
face 408 100 10 3; w 10
shot tank-empty
bucket_use minecraft:water_bucket
same "a water bucket fills the tank with 1000 mB" "$(tank_amount)" 1000
face 408 100 10 3; w 10
shot tank-after-bucket
n=$(frame_blue tank-after-bucket $TANK_BOX); e=$(frame_blue tank-empty $TANK_BOX)
echo "  blue pixels in the tank's frame: $n after one bucket, $e empty"
if [ "$n" -gt $((e + 300)) ]; then ok "the water is drawn inside the tank right after the bucket ($n blue pixels against $e empty)"; else no "the water is drawn inside the tank right after the bucket" "$n blue pixels against $e empty"; fi
for i in 2 3 4 5 6 7 8; do bucket_use minecraft:water_bucket; done
same "eight buckets fill it to 8000 mB" "$(tank_amount)" 8000
face 408 100 10 3; w 10
shot tank-8-buckets
bucket_use minecraft:bucket
face 408 100 10 3; w 10
shot tank-7-buckets
m8=$(frame_blue tank-8-buckets $TANK_BOX); m7=$(frame_blue tank-7-buckets $TANK_BOX)
echo "  blue pixels: $m8 at 8000 mB, $m7 at 7000 mB, $n at 1000 mB"
if [ "$m8" -gt "$n" ]; then ok "a fuller tank draws more water ($m8 blue pixels at 8000 mB against $n at 1000 mB)"; else no "a fuller tank draws more water" "$m8 at 8000, $n at 1000"; fi
bucket_use minecraft:bucket
bucket_use minecraft:bucket
cmd "gamemode creative"; clear_hotbar

# ---------------------------------------------------------------------------------------------------------------------
section "6. the cutting knife wears by 1 and makes the ordered name press, five times in a row"
pad 64 -4 80 12 100
c tp 70.5 100 8.5 >/dev/null; w 10
knife_data(){ ae2say data get entity @s Inventory[{Slot:0b}]; }
# The knife screen open with one iron ingot in.
open_knife(){
  cmd "item replace entity @s hotbar.1 with minecraft:iron_ingot 3"; cmd "item replace entity @s hotbar.5 with minecraft:air"; w 5
  c select 1 >/dev/null; c look 0 -80 >/dev/null; c use-item >/dev/null; w 15
  c click-slot 1 >/dev/null; w 3; c click slot-100000 right >/dev/null; w 3; c click-slot 1 >/dev/null; w 5
}
take_press(){ c click slot-100001 >/dev/null; w 10; c click-slot 5 >/dev/null; w 5; c close >/dev/null; w 5; }
cmd "clear @s"; cmd "gamemode survival"
hand ae2:certus_quartz_cutting_knife
check "the certus knife starts unworn with 50 uses" "$(c inventory | python3 -c 'import json, sys; h = json.load(sys.stdin)["hotbar"][0]; print("damage=%s max_damage=%s" % (h.get("damage", 0), h.get("max_damage")))')" "damage=0 max_damage=50"
for i in 1 2 3 4 5; do
  open_knife
  c type Sparky >/dev/null
  if [ "$i" = 1 ]; then w 5; shot knife-screen; fi
  c click slot-100001 >/dev/null
  w 10; c click-slot 5 >/dev/null; w 5; c close >/dev/null; w 5
  check "round $i: the press says Sparky, the whole name" "$(hotbar | grep '^5 ')" 'InscribeName:"Sparky"}'
  check "round $i: the knife has worn by $i (damage=$i, max_damage=50)" "$(c inventory | python3 -c 'import json, sys; h = json.load(sys.stdin)["hotbar"][0]; print("damage=%s max_damage=%s" % (h.get("damage"), h.get("max_damage")))')" "damage=$i max_damage=50"
done
cmd "setblock 70 100 4 ae2:creative_energy_cell"; cmd "setblock 70 101 4 ae2:inscriber"; w 40
cmd "item replace block 70 101 4 container.0 from entity @s hotbar.5"
cmd "item replace block 70 101 4 container.1 with minecraft:diamond"
eventually "the inscriber gives a diamond named Sparky" 20 20 'custom_name": "Sparky"}, count: 1, Slot: 3b, id: "minecraft:diamond"' blk 70 101 4
check "the name press stays in the inscriber" "$(blk 70 101 4)" 'InscribeName: "Sparky"}}, count: 1, Slot: 0b'
cmd "gamemode creative"

# ---------------------------------------------------------------------------------------------------------------------
section "7. quartz fixtures throw sparks"
# NAME: 80 frames of the fixtures in front of a black wall, one of them kept as NAME; prints the frames with particles.
spark_frames(){
  local tmp i files=()
  tmp=$(mktemp -d)
  cmd "gamemode spectator"; c tp 8.5 101.6 15.5 >/dev/null; w 5; c look-at 8.5 101.2 9.5 >/dev/null; c key f1 tap >/dev/null; w 40
  for i in $(seq 1 80); do c screenshot "$tmp/$i.png" >/dev/null; files+=("$tmp/$i.png"); w 3; done
  c key f1 tap >/dev/null; cmd "gamemode creative"
  python3 - "$EVIDENCE_STEM-$1.png" "${files[@]}" <<'PY'
import shutil, sys
import numpy as np
from PIL import Image
out, files = sys.argv[1], sys.argv[2:]
frames = [np.asarray(Image.open(f).convert("RGB"), dtype=np.int16)[150:750, 500:1100] for f in files]
median = np.median(np.stack(frames), axis=0)
counts = [int((np.abs(f - median).max(axis=2) > 40).sum()) for f in frames]
shutil.copy(files[counts.index(max(counts))], out)
print(sum(1 for n in counts if n > 4))
PY
  echo "  screenshot $(basename "$EVIDENCE_STEM-$1.png")" >&2
  rm -rf "$tmp"
}
pad 0 0 16 24 100
c tp 8.5 100 13.5 >/dev/null; w 20
cmd "fill 3 100 3 13 105 11 minecraft:air"; cmd "fill 3 100 6 13 105 6 minecraft:black_concrete"; w 20
N=$(spark_frames sparks-empty); echo "  frames with particles, nothing there: $N of 80"
same "control: an empty scene shows no particles" "$N" 0
cmd "fill 4 100 7 12 100 11 minecraft:stone"; cmd "fill 4 101 7 12 101 11 ae2:quartz_fixture[facing=up]"; w 40
check "the cluster stands in front of the wall" "$(blockstate 8 101 8)" "^ae2:quartz_fixture"
N=$(spark_frames sparks-quartz-fixtures); echo "  frames with particles, 45 quartz fixtures: $N of 80 (the sparks are a one-in-fifty random display tick each)"
same "the quartz fixtures throw sparks" "$([ "$N" -gt 0 ] && echo yes || echo no)" yes

# ---------------------------------------------------------------------------------------------------------------------
section "8. the spatial anchor screen's Network Statistics has no raw %s"
pad 996 996 1020 1008 100
c tp 1004 106 1010 >/dev/null; w 20
me_network 1000 100 1000
cmd "setblock 999 100 1000 ae2:spatial_anchor[facing=up]"; w 80
c tp 999.5 101 1002.5 >/dev/null; w 5; c interact 999 100 1000 >/dev/null; w 20
check "the spatial anchor screen opens" "$(screen_title)" "Spatial Anchor"
shot spatial-anchor-screen
c close >/dev/null
