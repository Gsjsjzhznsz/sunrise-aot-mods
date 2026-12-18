#!/bin/bash
# Five AE2 base rows in game: sub-screens (priority, terminal settings, craft amount, craft confirm), fluids drawn in screens,
# terminal client options (style, margin, large font, coloured crafting status), part and facade placement preview, sky
# stone chest lid and tank.
# WORLD=AE2TestScreens EVIDENCE=docs/evidence/ae2-base/screens_visuals EVIDENCE_NAME=ae2-screens-visuals tests/ingame.sh tests/ae2/screens_visuals.sh
if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  exec "$(cd "$(dirname "$0")/../.." && pwd)/tests/ingame.sh" "$0"
fi
. "$KIT_ROOT/tests/ae2/lib.sh"

# GUI points below assume the kit's 534x300 GUI and its 1600x900 frame (the offscreen window), as the planner suite's clicks do.
blk(){ ae2say data get block "$@"; }
screen_title(){ c screen | python3 -c 'import json, sys; print(" ".join(t["text"] for t in json.load(sys.stdin).get("title", [])))'; }
screen_kind(){ c state | python3 -c 'import json, sys; print(json.load(sys.stdin)["screen"])'; }
inv_count(){ c inventory | python3 -c 'import json, sys; print(json.load(sys.stdin)["counts"].get(sys.argv[1], 0))' "$1"; }
held_item(){ c inventory | python3 -c 'import json, sys; print(json.load(sys.stdin)["hotbar"][0].get("item"))'; }
clear_hotbar(){ local i; for i in 0 1 2 3 4 5 6 7 8; do cmd "item replace entity @s hotbar.$i with minecraft:air"; done; }
CLIENT_JSON=$GAME_DIR/config/ae2/client.json
# SECTION KEY: a client.json value.
client_get(){ python3 - "$CLIENT_JSON" "$1" "$2" <<'PY'
import json, sys
path, section, key = sys.argv[1:]
print(json.load(open(path)).get(section, {}).get(key, "missing"))
PY
}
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
# N: how many pixels of two saved frames differ inside the box X0 Y0 X1 Y1 (frame pixels), by more than 24 in a channel.
frame_diff(){ python3 - "$EVIDENCE_STEM-$1.png" "$EVIDENCE_STEM-$2.png" "$3" "$4" "$5" "$6" <<'PY'
import sys
from PIL import Image, ImageChops
a, b = (Image.open(p).convert("RGB") for p in sys.argv[1:3])
box = tuple(int(v) for v in sys.argv[3:7])
d = ImageChops.difference(a.crop(box), b.crop(box))
print(sum(1 for px in d.getdata() if max(px) > 24))
PY
}
# SHOT X0 Y0 X1 Y1: the mean brightness of a box of a saved frame.
frame_mean(){ python3 - "$EVIDENCE_STEM-$1.png" "$2" "$3" "$4" "$5" <<'PY'
import sys
from PIL import Image
px = list(Image.open(sys.argv[1]).convert("L").crop(tuple(int(v) for v in sys.argv[2:6])).getdata())
print(round(sum(px) / len(px), 1))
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
# SHOT X0 Y0 X1 Y1: "colours=N magenta=M grey=G": the distinct colours, the missing-texture magenta pixels and the plain grey ones in a box of a frame.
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
# NAME SHOT X0 Y0 X1 Y1: a fluid drawn in a screen is not the missing-texture magenta and not a blank grey cell.
fluid_drawn(){
  local r; r=$(frame_colours "$2" "$3" "$4" "$5" "$6")
  echo "  $1: $r"
  case "$r" in *"magenta=0 "*) ;; *) no "$1 has no missing-texture pixels" "$r"; return;; esac
  local c g n; c=${r#colours=}; c=${c%% *}; g=${r#*grey=}; g=${g%% *}; n=${r##* of }
  if [ "$g" -lt $((n / 4)) ]; then ok "$1 is drawn (no missing-texture pixels, $c colours)"; else no "$1 is drawn, not a blank cell" "$r"; fi
}
# NAME SHOT X0 Y0 X1 Y1: the fluid is drawn from a sprite with texture (at least six colours), not one flat tint.
fluid_textured(){
  local r c; r=$(frame_colours "$2" "$3" "$4" "$5" "$6"); c=${r#colours=}; c=${c%% *}
  if [ "$c" -ge 6 ]; then ok "$1 is textured ($c colours)"; else no "$1 is textured, not a flat swatch" "$r"; fi
}
# Opens the terminal part at 206 100 2 from the east.
term_open(){ c tp 208.5 100 2.5 >/dev/null; w 3; c look-at block 206 100 2 >/dev/null; w 3; c interact 206 100 2 >/dev/null; w 10; }
# The style button is the sixth of the toolbar; each click moves the window as the rows change, so it is found again each time.
# The style is the client's own state, saved to client.json as it changes, so only a click changes it while the game runs.
style_click(){ read -r OX OY ROWS <<< "$(term_geom)"; c click-at "$((OX - 12))" "$((OY + 116))" >/dev/null; w 10; read -r OX OY ROWS <<< "$(term_geom)"; }
# STYLE: clicks the style button until client.json has STYLE (the terminal is open).
style_to(){ local i; for i in 1 2 3 4; do [ "$(client_get terminals terminalStyle)" = "$1" ] && return 0; style_click; done; [ "$(client_get terminals terminalStyle)" = "$1" ]; }
# INDEX: the GUI point of the terminal's Nth item slot of the open terminal.
term_slot_xy(){ local g; read -r ox oy rows <<< "$(term_geom)"; echo "$((ox + 16 + 18 * ($1 % 9))) $((oy + 26 + 18 * ($1 / 9)))"; }

# ---------------------------------------------------------------------------------------------------------------------
section "fixture: ME network with a fluid cell, an item cell, a pattern provider, a crafting CPU, a terminal and an encoder"
pad 200 -4 262 40 100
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
term_open
if style_to small; then ok "the terminal starts at the small style"; else no "the terminal starts at the small style" "$(client_get terminals terminalStyle)"; fi
c close >/dev/null; w 3

# ---------------------------------------------------------------------------------------------------------------------
section "sub-screen: priority (drive, interface, storage bus)"
# The priority tab is the wrench at the top right of the window, 22 px wide from 154; the drive's window top is 51, the interface's 48.
PRIO_TAB="345 60"
# The priority window is 176x125, centred in the 534x300 GUI: the steps are rows at 30 and 72.
PRIO_PLUS10="241 127"; PRIO_MINUS10="241 169"; PRIO_PLUS100="277 127"; PRIO_MINUS100="277 169"
face $ME_DRIVE 2; c interact $ME_DRIVE >/dev/null; w 8
check "the drive screen opens" "$(screen_title)" "ME Drive"
shot drive-screen-with-priority-tab
# shellcheck disable=SC2086
c click-at $PRIO_TAB >/dev/null; w 8
same "the priority tab opens the Priority sub-screen" "$(screen_title)" "Priority"
shot priority-sub-screen
c type "42" >/dev/null; w 5
shot priority-42-typed
eventually "typing 42 saves it on the drive" 10 5 "priority: 42L" blk $ME_DRIVE
# shellcheck disable=SC2086
c click-at $PRIO_PLUS10 >/dev/null; w 8
eventually "the +10 button steps it to 52" 10 5 "priority: 52L" blk $ME_DRIVE
# shellcheck disable=SC2086
c click-at $PRIO_MINUS10 >/dev/null; w 8
eventually "the -10 button steps it back to 42" 10 5 "priority: 42L" blk $ME_DRIVE
# shellcheck disable=SC2086
c click-at $PRIO_MINUS100 >/dev/null; w 8
eventually "the -100 button steps it to -58 (negative priorities work)" 10 5 "priority: -58L" blk $ME_DRIVE
# shellcheck disable=SC2086
c click-at $PRIO_PLUS100 >/dev/null; w 8
eventually "the +100 button steps it back to 42" 10 5 "priority: 42L" blk $ME_DRIVE
c key enter tap >/dev/null; w 10
same "Enter returns to the drive's own screen" "$(screen_title)" "ME Drive"
shot priority-back-on-drive
# shellcheck disable=SC2086
c click-at $PRIO_TAB >/dev/null; w 8
same "the priority tab opens again on the saved value" "$(screen_title)" "Priority"
shot priority-reopened-keeps-42
c key enter tap >/dev/null; w 8
check "the drive keeps priority 42 after returning" "$(blk $ME_DRIVE)" "priority: 42L"
c close >/dev/null; w 3
same "the screen closes cleanly" "$(screen_kind)" playing

face $ME_IFACE 2; c interact $ME_IFACE >/dev/null; w 8
check "the interface screen opens" "$(screen_title)" "ME Interface"
# shellcheck disable=SC2086
c click-at $PRIO_TAB >/dev/null; w 8
same "the interface's priority tab opens the Priority sub-screen" "$(screen_title)" "Priority"
c type "7" >/dev/null; w 5
eventually "typing 7 saves it on the interface" 10 5 "priority: 7L" blk $ME_IFACE
shot priority-sub-screen-interface
c key enter tap >/dev/null; w 10
same "Enter returns to the interface's screen" "$(screen_title)" "ME Interface"
c close >/dev/null; w 3

hand ae2:storage_bus
c tp 202.5 100 2.5 >/dev/null; w 3; c look-at block 205 100 2 >/dev/null; w 3; c interact 205 100 2 >/dev/null; w 5
clear_hotbar
BUS="204 100 2"
check "the storage bus is on the cable's west side" "$(c block $BUS)" "ae2:storage_bus"
c tp 202.5 100 2.5 >/dev/null; w 3; c look-at block $BUS >/dev/null; w 3; c interact $BUS >/dev/null; w 8
check "the storage bus screen opens" "$(screen_title)" "Storage Bus"
shot storage-bus-screen-with-priority-tab
c click-at 345 36 >/dev/null; w 8
same "the storage bus's priority tab opens the Priority sub-screen" "$(screen_title)" "Priority"
c type "9" >/dev/null; w 5
shot priority-sub-screen-storage-bus
c key enter tap >/dev/null; w 10
check "Enter returns to the storage bus's screen" "$(screen_title)" "Storage Bus"
c close >/dev/null; w 3
echo "  storage bus priority in the cable's data (info, the part's key is not read back as a pass/fail): $(blk 205 100 2 | grep -o 'priority[^,}]*' | head -2 | tr '\n' ' ')"

# ---------------------------------------------------------------------------------------------------------------------
section "sub-screen: terminal settings (client screen over the terminal)"
term_open
check "the terminal opens" "$(screen_title)" "ME Terminal"
read -r OX OY ROWS <<< "$(term_geom)"
echo "  terminal window at $OX,$OY with $ROWS rows"
same "the small style shows 3 rows" "$ROWS" 3
shot terminal-list
# The settings wrench is the fifth button of the toolbar left of the window; the screen is 200x216 centred: the first box at 10, 25.
c click-at "$((OX - 12))" "$((OY + 96))" >/dev/null; w 8
shot terminal-settings-screen
SET_BOX="184 74"
same "the pin box is on by default in client.json" "$(client_get terminals pinAutoCraftedItems)" True
# shellcheck disable=SC2086
c click-at $SET_BOX >/dev/null; w 10
same "unticking Pin auto-crafted items saves terminals.pinAutoCraftedItems false in client.json" "$(client_get terminals pinAutoCraftedItems)" False
shot terminal-settings-pin-off
# shellcheck disable=SC2086
c click-at $SET_BOX >/dev/null; w 10
same "ticking it again saves true" "$(client_get terminals pinAutoCraftedItems)" True
# shellcheck disable=SC2086
c click-at $SET_BOX >/dev/null; w 10
# The back tab at the top right of the settings window (178, 0): back to the terminal, which still has its menu.
c click-at 356 53 >/dev/null; w 8
same "the back tab returns to the terminal's menu" "$(screen_title)" "ME Terminal"
shot terminal-after-settings
c close >/dev/null; w 3

# ---------------------------------------------------------------------------------------------------------------------
section "sub-screens: craft amount and craft confirm (a craftable item and a craftable fluid)"
term_open
read -r X Y <<< "$(term_slot_xy 1)"
c click-at "$X" "$Y" >/dev/null; w 10
same "a click on the craftable planks opens the Select Amount sub-screen" "$(screen_title)" "Select Amount"
shot craft-amount-planks
# The amount window is 176x107 centred: the back tab at (154, 0), Next at (120, 51); +10 is the second step of the top row.
c click-at 241 136 >/dev/null; w 4
shot craft-amount-planks-plus10
c click-at 344 107 >/dev/null; w 10
same "the back tab returns to the terminal" "$(screen_title)" "ME Terminal"
read -r X Y <<< "$(term_slot_xy 1)"
c click-at "$X" "$Y" >/dev/null; w 10
c click-at 318 157 >/dev/null; w 40
check "Next opens the Crafting Plan sub-screen" "$(screen_title)" "Crafting Plan"
shot craft-confirm-planks
c click-at 179 238 >/dev/null; w 10
same "Cancel on the plan returns to the Select Amount sub-screen it came from" "$(screen_title)" "Select Amount"
c click-at 344 107 >/dev/null; w 10
same "and its back tab returns to the terminal" "$(screen_title)" "ME Terminal"

read -r X Y <<< "$(term_slot_xy 3)"
c click-at "$X" "$Y" >/dev/null; w 10
same "a click on the craftable lava (a fluid) opens the Select Amount sub-screen" "$(screen_title)" "Select Amount"
shot craft-amount-lava
c click-at 318 157 >/dev/null; w 40
check "Next opens the Crafting Plan sub-screen for lava" "$(screen_title)" "Crafting Plan"
shot craft-confirm-lava
c click-at 335 238 >/dev/null; w 20
same "Start returns to the terminal" "$(screen_title)" "ME Terminal"
eventually "the job pushed the magma block into the chest beside the provider" 20 10 "magma_block" c container 205 100 4
c close >/dev/null; w 3

section "crafting status: the running job, coloured and plain"
term_open
read -r OX OY ROWS <<< "$(term_geom)"
c click-at "$((OX + 182))" "$((OY + 7))" >/dev/null; w 15
shot crafting-status-coloured
client_set client useColoredCraftingStatus false
w 5
shot crafting-status-plain
client_set client useColoredCraftingStatus true
w 5
shot crafting-status-coloured-again
n=$(frame_diff crafting-status-coloured crafting-status-plain 610 230 815 300)
echo "  pixels that differ in the first job row, coloured against plain: $n"
if [ "$n" -gt 500 ]; then ok "useColoredCraftingStatus false turns the job row's colour off ($n pixels)"; else no "useColoredCraftingStatus false turns the job row's colour off" "$n pixels differ"; fi
n=$(frame_diff crafting-status-coloured crafting-status-coloured-again 610 230 815 300)
if [ "$n" -lt 50 ]; then ok "and true brings it back ($n pixels differ from the first frame)"; else no "useColoredCraftingStatus true brings the colour back" "$n pixels differ"; fi
c key escape tap >/dev/null; w 5
c close >/dev/null; w 3

# ---------------------------------------------------------------------------------------------------------------------
section "fluids drawn in screens: terminal, craft amount, craft confirm, crafting status, encoder, interface"
echo "  frames: the terminal list, the craft amount, plan and status screens above; the encoder and interface below"
# Boxes are the cells' interiors in the 1600x900 frame (GUI scale 3). Terminal slots 3 (lava) and 5 (water), from the 3-row small style.
fluid_drawn "terminal grid: lava" terminal-list 700 262 740 292
fluid_drawn "terminal grid: water" terminal-list 806 262 846 292
fluid_drawn "craft amount: lava" craft-amount-lava 612 456 646 490
fluid_drawn "craft confirm: lava to craft" craft-confirm-lava 828 216 858 246
fluid_drawn "crafting status: lava" crafting-status-coloured 765 249 795 279
hand ae2:pattern_encoding_terminal
clear_hotbar
cmd "item replace entity @s hotbar.7 with ae2:processing_pattern[custom_data={\"ae2:pattern\":{in:[\"1*minecraft:ice|0|0|\"],out:[\"1000*~minecraft:lava|0|0|\",\"3*minecraft:cobblestone|0|0|\"]}}] 1"; w 3
c tp 208.5 100 1.5 >/dev/null; w 3; c look-at block 206 100 1 >/dev/null; w 3; c interact 206 100 1 >/dev/null; w 10
check "the pattern encoding terminal opens" "$(screen_title)" "Pattern Encoding Terminal"
c click-slot 7 >/dev/null; w 2; c click-slot 100002 >/dev/null; w 8
shot encoder-processing-pattern-fluid-output
fluid_drawn "pattern encoding terminal: processing output lava" encoder-processing-pattern-fluid-output 845 363 877 395
c click-slot 100002 >/dev/null; w 2; c click-slot 7 >/dev/null; w 3
c close >/dev/null; w 3
clear_hotbar

face $ME_IFACE 2; c interact $ME_IFACE >/dev/null; w 8
cmd "item replace entity @s hotbar.8 with minecraft:water_bucket 1"; w 3
read -r CX CY <<< "$(me_config_xy 0)"
c click-slot 8 >/dev/null; w 2; c click-at "$CX" "$CY" >/dev/null; w 40
check "a water bucket on the config cell sets 1000 mB of water as the stock" "$(blk $ME_IFACE)" 'ghosts: "~minecraft:water|0|0| 1000'
check "the interface's tank fills with the 1000 mB of water from the network" "$(blk $ME_IFACE)" 'fluids: \[{Fluid: "minecraft:water", Amount: 1000}'
c click-slot 8 >/dev/null; w 2
shot interface-fluid-tank
fluid_drawn "interface: the stored water tank" interface-fluid-tank 570 362 600 392
fluid_textured "interface: the stored water tank" interface-fluid-tank 570 362 600 392
c click-at "$CX" "$CY" >/dev/null; w 5
cmd "item replace entity @s hotbar.8 with minecraft:air"; c close >/dev/null; w 3
fluid_textured "terminal grid: lava" terminal-list 700 262 740 292
fluid_textured "terminal grid: water" terminal-list 806 262 846 292
fluid_textured "craft amount: lava" craft-amount-lava 612 456 646 490
fluid_textured "craft confirm: lava to craft" craft-confirm-lava 828 216 858 246
fluid_textured "crafting status: lava" crafting-status-coloured 765 249 795 279
fluid_textured "pattern encoding terminal: processing output lava" encoder-processing-pattern-fluid-output 845 363 877 395

# ---------------------------------------------------------------------------------------------------------------------
section "terminal client options: style, margin, large font (client.json)"
term_open
read -r OX OY ROWS <<< "$(term_geom)"
same "the style starts at small (3 rows)" "$ROWS" 3
same "client.json starts at small" "$(client_get terminals terminalStyle)" small
shot terminal-style-small-margin-25
style_click; style_click; style_click
same "at the default margin 25 the full style is saved (client.json)" "$(client_get terminals terminalStyle)" full
echo "  rows at margin 25: small 3, full $ROWS (the 300 px GUI leaves no room for more)"
shot terminal-style-full-margin-25
style_click
same "a fourth click is back at small (the style cycles)" "$(client_get terminals terminalStyle):$ROWS" "small:3"
c close >/dev/null; w 3

client_set client terminalMargin 0
term_open
read -r OX OY ROWS <<< "$(term_geom)"
same "terminalMargin 0, small style: 3 rows" "$ROWS" 3
# The window keeps its size when the button is clicked (the tooltip and client.json change); the new rows show when the terminal is opened again.
for want in medium:5 tall:7 full:10; do
  style_click
  same "terminalMargin 0: a click saves ${want%%:*} in client.json" "$(client_get terminals terminalStyle)" "${want%%:*}"
  c close >/dev/null; w 3; term_open
  read -r OX OY ROWS <<< "$(term_geom)"
  same "reopened, the ${want%%:*} style shows ${want##*:} rows" "$ROWS" "${want##*:}"
  shot "terminal-style-${want%%:*}-margin-0-reopened"
done
c close >/dev/null; w 3
client_set client terminalMargin 10
term_open
read -r OX OY ROWS <<< "$(term_geom)"
echo "  full style at margin 10: $ROWS rows"
if [ "$ROWS" -gt 3 ] && [ "$ROWS" -lt 10 ]; then ok "terminalMargin 10 leaves the full style between 3 and 10 rows ($ROWS)"; else no "terminalMargin 10 leaves the full style between 3 and 10 rows" "$ROWS"; fi
shot terminal-style-full-margin-10
c close >/dev/null; w 3
client_set client terminalMargin 80
term_open
read -r OX OY ROWS <<< "$(term_geom)"
same "terminalMargin 80 shrinks the full style to 3 rows" "$ROWS" 3
shot terminal-style-full-margin-80
c close >/dev/null; w 3
client_set client terminalMargin 25
term_open
shot terminal-large-font-off
client_set client useTerminalUseLargeFont true
w 5
shot terminal-large-font-on
n=$(frame_diff terminal-large-font-off terminal-large-font-on 520 140 1030 330)
echo "  pixels that differ in the grid, large font against small: $n"
if [ "$n" -gt 100 ]; then ok "useTerminalUseLargeFont true redraws the amounts and the Craft labels ($n pixels)"; else no "useTerminalUseLargeFont true redraws the amounts and the Craft labels" "$n pixels differ"; fi
client_set client useTerminalUseLargeFont false
if style_to small; then ok "the style button cycles back to small and saves it"; else no "the style button cycles back to small" "$(client_get terminals terminalStyle)"; fi
c close >/dev/null; w 3

# ---------------------------------------------------------------------------------------------------------------------
section "part and facade placement preview (showPlacementPreview)"
# The west side of the cable at 205 100 1 is free: aim at it from the west; the floor beside the cable is at 203 99 1.
preview_shots(){ # NAME ITEM AIM_X AIM_Y AIM_Z: the held item, aimed at a block, with the preview on and off
  clear_hotbar; hand "$2"
  c tp 202.5 100 1.5 >/dev/null; w 3; c look-at block "$3" "$4" "$5" >/dev/null; w 20
  shot "preview-$1-on"
  client_set client showPlacementPreview false; w 5
  shot "preview-$1-off"
  client_set client showPlacementPreview true; w 5
}
preview_shots terminal-on-cable ae2:terminal 205 100 1
shot preview-terminal-on-cable-on-again
n=$(frame_diff preview-terminal-on-cable-on preview-terminal-on-cable-off 720 300 1040 500)
echo "  pixels that differ, terminal on the cable, preview on against off: $n"
if [ "$n" -gt 150 ]; then ok "a terminal in hand aimed at the cable draws its preview (on differs from off by $n pixels)"; else no "a terminal in hand aimed at the cable draws its preview" "$n pixels differ"; fi
n=$(frame_diff preview-terminal-on-cable-on preview-terminal-on-cable-on-again 720 300 1040 500)
if [ "$n" -lt 50 ]; then ok "two frames with the preview on are the same ($n pixels differ: the diff is not noise)"; else no "two frames with the preview on are the same" "$n pixels differ"; fi
preview_shots facade-on-cable "ae2:facade[custom_data={item:\"minecraft:stone\"}]" 205 100 1
n=$(frame_diff preview-facade-on-cable-on preview-facade-on-cable-off 720 300 1040 500)
echo "  pixels that differ, facade on the cable, preview on against off: $n"
if [ "$n" -gt 150 ]; then ok "a facade in hand aimed at the cable draws its preview ($n pixels)"; else no "a facade in hand aimed at the cable draws its preview" "$n pixels differ"; fi
preview_shots import-bus-beside-cable ae2:import_bus 203 99 1
n=$(frame_diff preview-import-bus-beside-cable-on preview-import-bus-beside-cable-off 720 300 1040 500)
echo "  pixels that differ, import bus aimed at the floor beside the cable, on against off: $n"
if [ "$n" -gt 150 ]; then ok "an import bus aimed at the floor beside the cable draws its preview where its block would stand ($n pixels)"; else no "an import bus beside the cable draws its preview" "$n pixels differ"; fi
preview_shots facade-beside-cable "ae2:facade[custom_data={item:\"minecraft:stone\"}]" 203 99 1
n=$(frame_diff preview-facade-beside-cable-on preview-facade-beside-cable-off 720 300 1040 500)
if [ "$n" -lt 50 ]; then ok "a facade aimed at the floor (no cable bus) draws no preview ($n pixels)"; else no "a facade aimed at the floor draws no preview" "$n pixels differ"; fi
preview_shots stone-on-cable minecraft:stone 205 100 1
n=$(frame_diff preview-stone-on-cable-on preview-terminal-on-cable-off 720 300 1040 500)
if [ "$n" -lt 50 ]; then ok "a block in hand aimed at the cable draws no preview ($n pixels from the plain frame)"; else no "a block in hand aimed at the cable draws no preview" "$n pixels differ"; fi
clear_hotbar

# ---------------------------------------------------------------------------------------------------------------------
section "sky stone chests: container and lid"
cmd "setblock 230 100 10 ae2:sky_stone_chest[facing=south]"; cmd "setblock 220 100 10 ae2:smooth_sky_stone_chest[facing=south]"; w 5
# From 3 blocks south of the chest the view faces it; moved 3 blocks east afterwards (the window never covers the left edge) the chest is 40 degrees off to the left.
aside(){ c tp "$(($1 + 3)).5" 100 13.5 >/dev/null; w 10; }
face 230 100 10 3; aside 230; shot chest-closed
face 230 100 10 3; c interact 230 100 10 >/dev/null; w 10
same "the sky stone chest opens its screen" "$(screen_title)" "Sky Stone Chest"
check "its block entity is marked open while the screen is open" "$(blk 230 100 10)" "open: 1b"
shot chest-screen
cmd "item replace entity @s hotbar.8 with minecraft:cobblestone 10"; w 3
c click-slot 8 >/dev/null; w 3; c click-slot 100000 >/dev/null; w 8
check "a stack clicked into the chest's first slot is stored (36 slots)" "$(blk 230 100 10)" 'cobblestone'
aside 230; w 20
shot chest-open-lid
c close >/dev/null; w 3
eventually "the lid state is closed again after the screen closes" 10 5 "open: 0b" blk 230 100 10
w 20
face 230 100 10 3; aside 230; shot chest-closed-again
n=$(frame_diff chest-closed chest-open-lid 0 200 540 500)
echo "  pixels that differ left of the window, chest closed against screen open: $n"
if [ "$n" -gt 300 ]; then ok "the lid is drawn open while the screen is open ($n pixels differ from the closed chest)"; else no "the lid is drawn open while the screen is open" "$n pixels differ"; fi
n=$(frame_diff chest-closed chest-closed-again 0 200 540 500)
if [ "$n" -lt 100 ]; then ok "and closed again afterwards ($n pixels from the first closed frame)"; else no "the lid is drawn closed again afterwards" "$n pixels differ"; fi
face 230 100 10 3; c interact 230 100 10 >/dev/null; w 8
c click-slot 100000 >/dev/null; w 2; c click-slot 9 >/dev/null; w 3
c close >/dev/null; w 3
same "the 10 cobblestone come back out of the chest" "$(inv_count minecraft:cobblestone)" 10
nocheck "the chest is empty afterwards" "$(blk 230 100 10)" "cobblestone"
clear_hotbar
cmd "item replace entity @s hotbar.8 with minecraft:cobblestone 10"; w 3
face 230 100 10 3; c interact 230 100 10 >/dev/null; w 8; c click-slot 8 >/dev/null; w 2; c click-slot 100001 >/dev/null; w 8
check "the stack is in the chest's second slot (kept for the restart)" "$(blk 230 100 10)" 'cobblestone'
c close >/dev/null; w 3

face 220 100 10 3; aside 220; shot smooth-chest-closed
face 220 100 10 3; c interact 220 100 10 >/dev/null; w 10
check "the smooth sky stone chest opens its screen" "$(screen_title)" "Sky Stone"
check "its block entity is marked open" "$(blk 220 100 10)" "open: 1b"
aside 220; w 20
shot smooth-chest-open-lid
n=$(frame_diff smooth-chest-closed smooth-chest-open-lid 0 200 540 500)
echo "  pixels that differ left of the window, smooth chest closed against screen open: $n"
if [ "$n" -gt 300 ]; then ok "the smooth chest's lid is drawn open while the screen is open ($n pixels)"; else no "the smooth chest's lid is drawn open while the screen is open" "$n pixels differ"; fi
c close >/dev/null; w 3
eventually "the smooth chest closes again" 10 5 "open: 0b" blk 220 100 10

# ---------------------------------------------------------------------------------------------------------------------
section "sky stone tank: buckets fill and empty it, the fluid is drawn inside"
cmd "setblock 240 100 10 ae2:sky_stone_tank"; w 5
cmd "gamemode survival"; w 3
clear_hotbar
tank_amount(){ blk 240 100 10 | grep -o 'Amount: [0-9]*' | grep -o '[0-9]*$'; }
bucket_use(){ hand "$1"; face 240 100 10 3; c interact 240 100 10 >/dev/null; w 8; }
bucket_use minecraft:water_bucket
same "a water bucket fills the tank with 1000 mB" "$(tank_amount)" 1000
check "the tank holds water" "$(blk 240 100 10)" 'Fluid: "minecraft:water"'
same "the bucket in hand is empty (survival)" "$(held_item)" minecraft:bucket
shot tank-1-bucket
TANK_BOX="660 290 940 500"
bucket_use minecraft:bucket
same "an empty bucket takes 1000 mB out of the tank" "$(tank_amount)" 0
same "and comes back as a water bucket" "$(held_item)" minecraft:water_bucket
check "the tank's fluid is empty again" "$(blk 240 100 10)" 'minecraft:empty'
shot tank-emptied
for i in 1 2 3 4 5 6 7 8; do bucket_use minecraft:water_bucket; done
same "eight buckets fill it to 8000 mB" "$(tank_amount)" 8000
shot tank-8-buckets
for i in 9 10 11 12 13 14 15 16; do bucket_use minecraft:water_bucket; done
same "sixteen buckets fill it to its 16000 mB capacity" "$(tank_amount)" 16000
shot tank-full
n=$(frame_blue tank-full $TANK_BOX); e=$(frame_blue tank-emptied $TANK_BOX)
echo "  blue pixels in the tank's frame: $n full, $e empty"
if [ "$n" -gt $((e + 300)) ]; then ok "the fluid is drawn inside the full tank ($n blue pixels against $e empty)"; else no "the fluid is drawn inside the full tank" "$n blue pixels full against $e empty"; fi
bucket_use minecraft:water_bucket
same "a seventeenth bucket does not fit: the tank stays at 16000 mB" "$(tank_amount)" 16000
same "and the bucket stays full (all or nothing)" "$(held_item)" minecraft:water_bucket
bucket_use minecraft:bucket
same "an empty bucket takes exactly one bucket out of the full tank" "$(tank_amount)" 15000
cmd "gamemode creative"; clear_hotbar

# ---------------------------------------------------------------------------------------------------------------------
section "after a restart: the saved options, priority, chest and tank"
client_set client terminalMargin 0
client_set client useTerminalUseLargeFont true
client_set client useColoredCraftingStatus false
term_open
if style_to full; then ok "the style button saves full before the restart"; else no "the style button saves full" "$(client_get terminals terminalStyle)"; fi
c close >/dev/null; w 3
kit_relaunch
c tp 208 101 8 >/dev/null; w 60
me_online "after the restart the network is online" $ME_CONTROLLER
same "client.json still has the pin box off (terminals.pinAutoCraftedItems)" "$(client_get terminals pinAutoCraftedItems)" False
same "client.json still has style full" "$(client_get terminals terminalStyle)" full
same "client.json still has margin 0" "$(client_get client terminalMargin)" 0
same "client.json still has the large font on" "$(client_get client useTerminalUseLargeFont)" True
same "client.json still has the coloured status off" "$(client_get client useColoredCraftingStatus)" False
check "the drive keeps priority 42" "$(blk $ME_DRIVE)" "priority: 42L"
check "the interface keeps priority 7" "$(blk $ME_IFACE)" "priority: 7L"
echo "  storage bus priority after the restart (info): $(blk 205 100 2 | grep -o 'priority[^,}]*' | head -2 | tr '\n' ' ')"
cmd "gamemode creative"; w 3
term_open
read -r OX OY ROWS <<< "$(term_geom)"
same "the restarted terminal shows the saved full style at margin 0 (10 rows)" "$ROWS" 10
shot terminal-after-restart-full-margin-0-large-font
c click-at "$((OX - 12))" "$((OY + 96))" >/dev/null; w 8
shot terminal-settings-after-restart
a=$(frame_mean terminal-settings-after-restart 543 213 562 232); u=$(frame_mean terminal-settings-pin-off 543 213 562 232); t=$(frame_mean terminal-settings-screen 543 213 562 232)
echo "  mean brightness inside the pin box: $a after the restart, $u unticked, $t ticked"
if python3 -c 'import sys; a, u, t = map(float, sys.argv[1:]); sys.exit(0 if abs(a - u) < abs(a - t) and abs(t - u) > 5 else 1)' "$a" "$u" "$t"; then ok "the terminal settings screen after the restart still shows the pin box unticked"; else no "the settings screen after the restart shows the pin box unticked" "$a / $u / $t"; fi
c key escape tap >/dev/null; w 5
c close >/dev/null; w 3
check "the sky stone chest kept its stack" "$(blk 230 100 10)" 'cobblestone'
same "the tank kept 15000 mB" "$(tank_amount)" 15000
face 240 100 10 3; shot tank-after-restart

term_open
if style_to small; then ok "the style is back at small for the next run"; else no "the style is back at small" "$(client_get terminals terminalStyle)"; fi
c close >/dev/null; w 3
client_set client terminalMargin 25
client_set client useTerminalUseLargeFont false
client_set client useColoredCraftingStatus true
client_set client showPlacementPreview true
client_set terminals pinAutoCraftedItems true
