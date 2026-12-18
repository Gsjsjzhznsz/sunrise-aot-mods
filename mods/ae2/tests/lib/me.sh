# shellcheck shell=bash disable=SC2034
# The powered ME network fixture (see tests/lib/README.md); needs kit.sh.

# X Y Z [CELL]: energy, controller, drive with CELL, interface along +x from X; cables south of the controller to ME_PORT.
me_network(){
  local x=$1 y=$2 z=$3 cell=${4:-ae2:item_storage_cell_64k}
  ME_ENERGY="$x $y $z"; ME_CONTROLLER="$((x + 1)) $y $z"; ME_DRIVE="$((x + 2)) $y $z"; ME_IFACE="$((x + 3)) $y $z"
  ME_PORT="$((x + 1)) $y $((z + 3))"
  cmd "setblock $ME_ENERGY ae2:creative_energy_cell"
  cmd "setblock $ME_CONTROLLER ae2:controller"
  cmd "setblock $ME_DRIVE ae2:drive"
  cmd "setblock $ME_IFACE ae2:interface"
  cmd "setblock $((x + 1)) $y $((z + 1)) ae2:fluix_glass_cable"
  cmd "setblock $((x + 1)) $y $((z + 2)) ae2:fluix_glass_cable"
  cmd "item replace block $ME_DRIVE container.0 with $cell 1"
  w 20
}
# X Y Z [SIDE]: AE2's own view of a node: `node grid=N online=B ... channels=N ...` or `node: no grid`.
me_node(){ say "ae2debug node $*" | python3 -c 'import json, sys; print(" ".join(json.load(sys.stdin).get("chat", [])))'; }
me_online(){ eventually "$1" 10 10 "online=true" me_node "${@:2}"; }
me_offline(){ eventually "$1" 10 10 "online=false\|no grid" me_node "${@:2}"; }
# ITEM COUNT: into the network through the interface's buffer, which an unconfigured interface empties into storage.
me_insert(){
  # shellcheck disable=SC2086
  c container $ME_IFACE "$1" "$2" >/dev/null
  local _
  for _ in $(seq 1 10); do w 10; [ "$(me_iface_items)" = "" ] && return 0; done
  echo "  me_insert: the interface still holds $(me_iface_items)"; return 1
}
# The interface's buffer as `<item>x<count>` words.
me_iface_items(){
  # shellcheck disable=SC2086
  c container $ME_IFACE | python3 -c '
import json, sys
print(" ".join("%sx%d" % (s["item"], s["count"]) for s in json.load(sys.stdin).get("slots", []) if s))'
}
# ITEM: how many the network holds, read by stocking a full stack of it in the interface (so at most one stack).
me_count(){
  local item=$1 n x y
  me_open_iface
  read -r x y <<< "$(me_config_xy 0)"
  cmd "item replace entity @s hotbar.8 with $item 64"; w 3
  c click-slot 8 >/dev/null; w 2; c click-at "$x" "$y" >/dev/null; w 2; c click-slot 8 >/dev/null
  w 30
  n=$(me_iface_items | tr ' ' '\n' | awk -F'x' -v i="$item" '$1 == i {s += $2} END {print s + 0}')
  c click-at "$x" "$y" >/dev/null; w 2
  cmd "item replace entity @s hotbar.8 with minecraft:air"; c close >/dev/null
  local _
  for _ in $(seq 1 10); do w 10; [ "$(me_iface_items)" = "" ] && break; done
  echo "$n"
}
me_open_iface(){
  cmd "gamemode creative"
  # shellcheck disable=SC2086
  face $ME_IFACE
  # shellcheck disable=SC2086
  c interact $ME_IFACE >/dev/null; w 5
}
# N: the GUI point of the open interface's config slot N, the row drawn 18 pixels above its storage slots.
me_config_xy(){
  c ui | python3 -c '
import json, sys
n = int(sys.argv[1])
for wd in json.load(sys.stdin)["widgets"]:
    if wd["id"] == "slot-%d" % (100000 + n):
        x, y, w, h = wd["bounds"]
        print(int(x + w / 2), int(y - 18 + h / 2))' "$1"
}
