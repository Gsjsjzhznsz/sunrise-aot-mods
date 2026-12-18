#!/bin/bash
# ME Requester in-game test suite; runs via tests/ingame.sh against a local singleplayer game only.
if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  exec "$(cd "$(dirname "$0")/../../.." && pwd)/tests/ingame.sh" "$0"
fi

blk(){ say "data get block $*" | python3 -c 'import json, sys; print("\n".join(json.load(sys.stdin).get("chat", [])))'; }
screen_title(){ c screen | python3 -c 'import json, sys; print(" ".join(t["text"] for t in json.load(sys.stdin).get("title", [])))'; }
screen_kind(){ c state | python3 -c 'import json, sys; print(json.load(sys.stdin)["screen"])'; }
# X Y Z N: the saved NBT of request slot N of the requester there.
req_slot(){ blk "$1" "$2" "$3" | python3 -c '
import re, sys
slots = re.findall(r"\{[^{}]*state: [01]b[^{}]*\}", sys.stdin.read())
n = int(sys.argv[1])
print(slots[n] if n < len(slots) else "no slot %d" % n)' "$4"; }
# X Y Z SIDE=part ...: a cable bus holding a fluix glass cable and those parts (sides 0 down .. 4 west, 5 east).
bus_cell(){
  local at="$1 $2 $3" nbt='cable:"ae2:fluix_glass_cable"' p; shift 3
  for p in "$@"; do nbt="$nbt,p${p%%=*}:{id:\"${p#*=}\"}"; done
  cmd "setblock $at minecraft:air"; cmd "setblock $at ae2:cable_bus{$nbt}"
}
# DX DY: the screen point of an offset inside the 195x231 terminal GUI.
term_xy(){
  c ui | python3 -c '
import json, sys
dx, dy = float(sys.argv[1]), float(sys.argv[2])
sw, sh = json.load(sys.stdin)["gui_size"]
print(int((sw - 195.0) / 2.0 + dx), int((sh - 231.0) / 2.0 + dy))' "$1" "$2"
}
# DX DY [right]
term_click(){
  local x y
  read -r x y <<< "$(term_xy "$1" "$2")"
  c click-at "$x" "$y" ${3:+"$3"} >/dev/null; w 3
}
row_y(){ echo $((19 + 19 * $1 + 9)); }
term_toggle(){ term_click 16 "$(row_y "$1")"; }
term_search_clear(){ term_click 136 10 right; }
term_search(){ c type "$1" >/dev/null; w 5; }
term_scroll_top(){ term_click 181 19; }
term_scroll_bottom(){ term_click 181 131; }
# The title area: leaves no tooltip over a list row.
term_unhover(){ term_click 60 8; }
# ROW ITEM AMOUNT BATCH
term_set_row(){
  local y; y=$(row_y "$1")
  cmd "item replace entity @s hotbar.7 with $2 1"; w 3
  c click-slot 7 >/dev/null; w 2
  term_click 33 "$y"
  c click-slot 7 >/dev/null; w 2
  cmd "item replace entity @s hotbar.7 with minecraft:air"; w 2
  term_click 67 "$y" right
  c type "$3" >/dev/null; w 2
  term_click 110 "$y" right
  c type "$4" >/dev/null; w 2
  term_click 138 "$y"; w 5
}
# PNG ROW: screenshots into PNG and names the colour of that row's status icon.
status_icon(){
  local x y gw
  read -r x y <<< "$(term_xy 155 "$(row_y "$2")")"
  gw=$(c ui | python3 -c 'import json, sys; print(json.load(sys.stdin)["gui_size"][0])')
  c screenshot "$1" >/dev/null
  python3 -c '
import sys
from PIL import Image
path, x, y, gui_w = sys.argv[1], float(sys.argv[2]), float(sys.argv[3]), float(sys.argv[4])
img = Image.open(path).convert("RGB")
scale = img.width / gui_w
rgb = img.getpixel((int((x + 0.5) * scale), int((y + 0.5) * scale)))
names = {(76, 175, 80): "green", (229, 57, 53): "red", (30, 136, 229): "blue", (255, 179, 0): "amber"}
print(names.get(rgb, "rgb%s" % (rgb,)))' "$1" "$x" "$y" "$gw"
}
# X Y Z FROMX: stand at FROMX and use that block with an empty hand.
use_empty_handed(){
  c close >/dev/null 2>&1; w 3
  cmd "item replace entity @s hotbar.0 with minecraft:air"; w 3; c select 1 >/dev/null
  c tp "$4" "$2" "$3.5" >/dev/null; w 3; c look-at block "$1" "$2" "$3" >/dev/null; w 3
  c interact "$1" "$2" "$3" >/dev/null; w 10
}
term_open(){ use_empty_handed 47 100 2 49.5; }

section "merequester: ME network fixture"
pad 20 -4 36 12 100
c tp 28 101 8 >/dev/null; w 20
me_network 24 100 0
# shellcheck disable=SC2086
me_online "merequester fixture controller is online" $ME_CONTROLLER
# shellcheck disable=SC2086
me_online "merequester fixture drive is online" $ME_DRIVE

section "merequester: slice 1 (requester block)"
skip "slice 1: merequester:requester joins the ME network at ME_PORT"
skip "slice 1: requester dispatches autocrafting to maintain threshold and batch"
skip "slice 1: requester config and state persist across kit_relaunch"

section "merequester: slice 2 (1) fixture"
pad 40 -4 56 12 100
c tp 48 101 8 >/dev/null; w 20
cmd "gamemode creative"
me_network 44 100 0
cmd "setblock 44 100 1 ae2:4k_crafting_storage"
cmd "setblock 46 100 1 ae2:pattern_provider"
cmd "setblock 47 100 1 ae2:molecular_assembler"
w 20
cmd 'item replace block 46 100 1 container.0 with ae2:crafting_pattern[minecraft:custom_data={"ae2:pattern":{in:["1*minecraft:oak_log|0|0|"],out:["4*minecraft:oak_planks|0|0|"]}}] 1'
# A birch pattern with no birch logs stored: without a pattern the request stays IDLE, never MISSING.
cmd 'item replace block 46 100 1 container.1 with ae2:crafting_pattern[minecraft:custom_data={"ae2:pattern":{in:["1*minecraft:birch_log|0|0|"],out:["4*minecraft:birch_planks|0|0|"]}}] 1'
w 10
me_online "slice 2 crafting CPU is online" 44 100 1
me_online "slice 2 pattern provider is online" 46 100 1
me_insert minecraft:oak_log 8
same "slice 2: 8 oak logs are in ME storage" "$(me_count minecraft:oak_log)" "8"

section "merequester: slice 2 (2) two requesters, one named Beta Stock"
cmd "setblock 45 100 3 merequester:requester[facing=south]"
cmd "setblock 46 100 2 ae2:fluix_glass_cable"
cmd 'setblock 46 100 3 merequester:requester[facing=south]{components:{"minecraft:custom_name":"Beta Stock"}}'
w 20
me_online "default-named requester is online" 45 100 3
me_online "Beta Stock requester is online" 46 100 3
check "the second requester's block data holds the name" "$(blk 46 100 3)" "Beta Stock"

section "merequester: slice 2 (3) flat terminal placed beside a cable"
check "the terminal item is named ME Requester Terminal" "$(say 'give @s merequester:requester_terminal 1')" "ME Requester Terminal"
cmd "clear @s merequester:requester_terminal"
hand merequester:requester_terminal
c tp 49.5 100 2.5 >/dev/null; w 3; c look-at block 46 100 2 >/dev/null; w 3
c interact 46 100 2 >/dev/null; w 10
check "the requester terminal was placed on the cable" "$(c block 47 100 2)" "merequester:requester_terminal"
me_online "flat terminal is online" 47 100 2
check "flat terminal uses 1 channel" "$(me_node 47 100 2)" "channels=1"
cmd "item replace entity @s hotbar.0 with minecraft:air"; w 10
shot terminal-placed

section "merequester: slice 2 (4) the terminal opens and lists requesters by name"
term_open
same "the requester terminal screen opens" "$(screen_title)" "ME Requ. Terminal"
term_unhover
shot terminal-two-requesters
term_scroll_bottom; term_unhover
shot terminal-default-group
term_scroll_top
term_toggle 1
eventually "row 1 is Beta Stock's first slot (toggled off)" 5 5 "state: 0b" req_slot 46 100 3 0
nocheck "the default-named requester was not touched" "$(blk 45 100 3)" "state: 0b"
term_toggle 1
eventually "Beta Stock's first slot toggled back on" 5 5 "state: 1b" req_slot 46 100 3 0

section "merequester: slice 2 (5) name search, remote edit drives autocrafting"
term_open
term_search "me req"
term_set_row 1 minecraft:oak_planks 8 4
check "remote ghost key reached the default-named requester" "$(req_slot 45 100 3 0)" "minecraft:oak_planks|0|0|"
check "remote amount reached it" "$(req_slot 45 100 3 0)" "amount: 8L"
check "remote batch reached it" "$(req_slot 45 100 3 0)" "batch: 4L"
nocheck "Beta Stock was hidden by the search and not edited" "$(blk 46 100 3)" "oak_planks"
term_unhover
shot terminal-search-edit
c close >/dev/null; w 3
eventually "autocrafting reaches at least 8 oak planks" 15 20 "^[89]$\|^[1-9][0-9]$" me_count minecraft:oak_planks
eventually "default-named requester returns to active=false" 20 10 "active=false" c block 45 100 3

section "merequester: slice 2 (6) right-click clears the search, name search, MISSING status"
term_open
term_search "me req"
term_search_clear
term_search "beta"
term_unhover
same "the slot's status icon is green before the edit" "$(status_icon "$GAME_DIR.status.png" 1)" "green"
term_set_row 1 minecraft:birch_planks 4 1
check "remote ghost key reached Beta Stock" "$(req_slot 46 100 3 0)" "minecraft:birch_planks|0|0|"
check "remote amount and batch reached Beta Stock" "$(req_slot 46 100 3 0)" "amount: 4L.*batch: 1L\|batch: 1L.*amount: 4L"
nocheck "the default-named requester did not get the birch edit" "$(blk 45 100 3)" "birch_planks"
eventually "Beta Stock goes active=true with birch logs absent" 20 10 "active=true" c block 46 100 3
term_unhover
eventually "the open terminal shows the MISSING icon (red)" 30 3 "^red$" status_icon "$EVIDENCE_STEM-terminal-missing-status.png" 1
echo "  screenshot $(basename "$EVIDENCE_STEM-terminal-missing-status.png")"

section "merequester: slice 2 (7) item name search, toggle, Enter submit, no match"
term_search_clear
term_search "oak"
term_toggle 1
eventually "toggle in the terminal disables the oak slot" 5 5 "state: 0b" req_slot 45 100 3 0
term_toggle 1
eventually "a second toggle enables it again" 5 5 "state: 1b" req_slot 45 100 3 0
term_click 67 "$(row_y 1)" right
c type 12 >/dev/null; w 2
c key enter tap >/dev/null; w 5
eventually "Enter submits the focused amount field" 5 5 "amount: 12L" req_slot 45 100 3 0
term_search_clear
term_search "zzz"
term_unhover
shot terminal-no-match

section "merequester: slice 2 (8) offline"
term_search_clear
same "the terminal is open before the cable is cut" "$(screen_title)" "ME Requ. Terminal"
# The drive and pattern provider bridge 45 100 1, so only the terminal's own cable disconnects it.
cmd "setblock 46 100 2 minecraft:air"
me_offline "flat terminal goes offline" 47 100 2
w 20
same "the screen stays open while offline" "$(screen_title)" "ME Requ. Terminal"
term_unhover
shot terminal-offline
cmd "setblock 46 100 2 ae2:fluix_glass_cable"
me_online "flat terminal is back online" 47 100 2
w 40
shot terminal-back-online

section "merequester: slice 2 (9) out of reach closes the screen"
term_open
same "the terminal is open before leaving reach" "$(screen_title)" "ME Requ. Terminal"
c tp 70 101 8 >/dev/null
eventually "the screen closes out of reach" 10 5 "^playing$" screen_kind
c tp 48 101 8 >/dev/null; w 10

section "merequester: slice 2 (10) cable bus form"
c close >/dev/null 2>&1
bus_cell 45 100 2 4=merequester:requester_terminal
w 20
me_online "hosted terminal online" 45 100 2 4
check "hosted terminal uses 1 channel" "$(me_node 45 100 2 4)" "channels=1"
use_empty_handed 45 100 2 43.5
same "the hosted terminal's screen opens" "$(screen_title)" "ME Requ. Terminal"
term_unhover
shot terminal-on-cable-bus
c close >/dev/null; w 3
bus_cell 45 100 2
w 20
nocheck "the empty cable bus has no west node" "$(me_node 45 100 2 4)" "online=true"
hand merequester:requester_terminal
c tp 43.5 100 2.5 >/dev/null; w 3; c look-at block 45 100 2 >/dev/null; w 3
c interact 45 100 2 >/dev/null; w 10
me_online "the item used on a cable bus side places an online part there" 45 100 2 4
cmd "item replace entity @s hotbar.0 with minecraft:air"; w 10
shot terminal-bus-placed
cmd "setblock 45 100 2 ae2:fluix_glass_cable"
me_online "flat terminal is online after restoring the cable" 47 100 2

section "merequester: slice 2 order by position within a name, item-placed name"
hand 'merequester:requester[minecraft:custom_name="Beta Stock"]'
c tp 44.5 100 5.5 >/dev/null; w 3
c place 44 100 3 >/dev/null; w 20
check "a named requester item was placed" "$(c block 44 100 3)" "merequester:requester"
me_online "the item-placed requester is online" 44 100 3
check "its block data holds the item's name" "$(blk 44 100 3)" "Beta Stock"
term_open
term_search "beta"
term_scroll_bottom; term_unhover
shot terminal-name-order
term_toggle 1
eventually "under one name the lower position lists first (row 1 is now 46 100 3)" 5 5 "state: 0b" req_slot 46 100 3 0
nocheck "the lower-position requester was not toggled" "$(blk 44 100 3)" "state: 0b"
term_toggle 1
eventually "46 100 3 slot 0 toggled back on" 5 5 "state: 1b" req_slot 46 100 3 0

section "merequester: slice 2 (11) removing the terminal closes the screen"
term_open
same "the terminal is open before removal" "$(screen_title)" "ME Requ. Terminal"
cmd "setblock 47 100 2 minecraft:air"
eventually "the screen closes when the terminal is removed" 10 5 "^playing$" screen_kind
me_offline "the removed terminal has no node" 47 100 2
