# shellcheck shell=bash disable=SC2086
# MP-6 (settles P1-3): the same terminal, interface and emitter actions in the Overworld (control) and the Nether.
# `button` actions travel as the engine's menu clicks, `payload` actions on the mod's own channels (ae2:craft, ae2:part).

declare -A D6=()
d6_title(){ c screen | python3 -c 'import json, sys; print(" ".join(t["text"] for t in json.load(sys.stdin).get("title", [])))'; }
d6_carried(){ c screen | python3 -c 'import json, sys; s = json.load(sys.stdin).get("carried"); print(s["item"] if s else "none")'; }
d6_data(){ reply "data get block $*"; }
d6_screen(){ c state | python3 -c 'import json, sys; print(json.load(sys.stdin)["screen"])'; }
# HEIGHT: "ox oy" of the open part screen, from its first inventory slot.
d6_origin(){ c ui | python3 -c '
import json, sys
for w in json.load(sys.stdin)["widgets"]:
    if w["id"] == "slot-9":
        print(int(w["bounds"][0] - 8), int(w["bounds"][1] - (float(sys.argv[1]) - 82)))' "$1"; }
# The point of the open terminal's first item cell (window geometry from hotbar slot 0 in the 300 px high GUI).
d6_term_cell(){ c ui | python3 -c '
import json, sys
for w in json.load(sys.stdin)["widgets"]:
    if w["id"] == "slot-0":
        x, y = w["bounds"][:2]
        print(int(x - 8) + 16, int((300 - 2 * (y - 126)) / 2) + 26)'; }
# KEY NAME PATTERN COMMAND...: records whether the action took effect.
d6_expect(){ local key=$1 name=$2; shift 2; if eventually "$name" 6 10 "$@"; then D6[$key]=ok; else D6[$key]=dropped; fi; }

d6_build(){
  pad 400 -4 416 12 100
  me_network 404 100 0
  D6_TERM="405 100 3"; D6_EMIT="405 100 4"
  cmd "setblock $D6_TERM ae2:cable_bus{cable:\"ae2:fluix_glass_cable\",p5:{id:\"ae2:terminal\"}}"
  cmd "setblock $D6_EMIT ae2:cable_bus{cable:\"ae2:fluix_glass_cable\",p1:{id:\"ae2:level_emitter\"}}"
  w 20
}
d6_open_emitter(){ goto 405.5 101 4.5; c look-at 405.5 100.97 4.5 >/dev/null; w 3; c interact $D6_EMIT >/dev/null; w 15; }

# PREFIX WHERE ITEM LEVEL: the five actions by mp1 where it stands.
d6_actions(){
  local p=$1 where=$2 item=$3 level=$4 x y ox oy
  # A mob in the way takes the click (seen with the Nether's own spawns).
  cmd "kill @e[type=!minecraft:player,distance=..64]"
  me_online "$where: the drive is online" $ME_DRIVE
  me_online "$where: the terminal is online" $D6_TERM 5
  me_insert minecraft:diamond 5 || no "$where: diamonds went into storage" "$(me_iface_items)"

  goto 407.5 100 3.5; c look-at 405.81 100.74 3.5 >/dev/null; w 3; c interact $D6_TERM >/dev/null; w 20
  same "$where: the terminal part opens its screen" "$(d6_screen)" container
  read -r x y <<< "$(d6_term_cell)"
  c click-at "$x" "$y" >/dev/null; w 5
  d6_expect "$p.take" "$where: [button] a terminal click takes the stored diamonds" "diamond" d6_carried
  shot "$p-terminal"
  [ "${D6[$p.take]}" = ok ] && { c click-at "$x" "$y" >/dev/null; w 5; }
  c close >/dev/null; w 5

  me_insert "$item" 32 || no "$where: $item went into storage" "$(me_iface_items)"
  me_open_iface
  check "$where: the interface opens" "$(d6_title)" "ME Interface"
  read -r x y <<< "$(me_config_xy 0)"
  cmd "item replace entity @s hotbar.8 with $item 64"; w 3
  c click-slot 8 >/dev/null; w 2; c click-at "$x" "$y" >/dev/null; w 5; c click-slot 8 >/dev/null; w 3
  d6_expect "$p.config" "$where: [button] the interface config slot reaches the server" "ghosts: \"$item|" d6_data $ME_IFACE
  d6_expect "$p.stock" "$where: [button] the interface stocks $item from the network" "${item}x32" me_iface_items
  cmd "item replace entity @s hotbar.8 with minecraft:air"; w 3
  c click-at "$x" "$((y - 18))" >/dev/null; w 10
  d6_expect "$p.amount" "$where: [payload ae2:craft] the set-amount button opens its sub-screen" "Amount" d6_title
  shot "$p-set-amount"
  c close >/dev/null; w 5

  d6_open_emitter
  read -r ox oy <<< "$(d6_origin 184)"
  [ -n "${ox:-}" ] || { no "$where: the level emitter opens" "$(c screen | head -c 300)"; return 1; }
  c click-at "$((ox - 12))" "$((oy + 16))" >/dev/null; w 10
  d6_expect "$p.mode" "$where: [button] the level emitter's mode button reaches the server" "below: 1" d6_data $D6_EMIT
  c click-at "$((ox + 61))" "$((oy + 48))" >/dev/null; w 3
  c type "$level" >/dev/null; w 5; c key enter tap >/dev/null; w 10
  d6_expect "$p.level" "$where: [payload ae2:part] the typed emitter level $level reaches the server" "level: ${level}L" d6_data $D6_EMIT
  shot "$p-emitter"
  c close >/dev/null; w 5
}

section "MP-6: control, mp1 in the Overworld"
as 1
cmd "gamemode creative"
goto 410 101 8
d6_build
same "mp1 is in the Overworld" "$(dimension)" "minecraft:overworld"
d6_actions ow Overworld minecraft:iron_ingot 40

section "MP-6: mp1 in the Nether, at the same coordinates"
cmd "execute in minecraft:the_nether run tp @s 410 101 8"
c --timeout 120 wait-ready >/dev/null; w 40
same "mp1 is in the Nether" "$(dimension)" "minecraft:the_nether"
d6_build
d6_actions nether Nether minecraft:gold_ingot 77

section "MP-6: the Overworld network at the same x,y,z is untouched"
if [ "$MP_CLIENTS" -ge 2 ]; then as 2; fi
cmd "execute in minecraft:overworld run tp @s 410 101 8"
c --timeout 120 wait-ready >/dev/null; w 20
same "mp$MP_PLAYER is in the Overworld" "$(dimension)" "minecraft:overworld"
me_open_iface
check "mp$MP_PLAYER opens the Overworld interface" "$(d6_title)" "ME Interface"
c close >/dev/null; w 3
IFACE_OW=$(d6_data $ME_IFACE)
check "its config slot is still iron" "$IFACE_OW" 'ghosts: "minecraft:iron_ingot|'
nocheck "no gold reached its config" "$IFACE_OW" "gold_ingot"
check "its emitter level is still 40" "$(d6_data $D6_EMIT)" "level: 40L"

section "MP-6: back in the Overworld the payload actions work again"
as 1
cmd "execute in minecraft:overworld run tp @s 410 101 8"
c --timeout 120 wait-ready >/dev/null; w 20
d6_open_emitter
read -r OX OY <<< "$(d6_origin 184)"
c click-at "$((OX + 61))" "$((OY + 48))" right >/dev/null; w 3
c type "55" >/dev/null; w 5; c key enter tap >/dev/null; w 10
d6_expect back.level "back in the Overworld: [payload ae2:part] the typed level 55 reaches the server" "level: 55L" d6_data $D6_EMIT
c close >/dev/null; w 5

d6_row(){ local p=$1 k out=; for k in take config stock mode amount level; do out="$out $k=${D6[$p.$k]:-not-run}"; done; echo "${out# }"; }
d6_all(){ local p=$1 want=$2 k; shift 2; for k in "$@"; do [ "${D6[$p.$k]:-}" = "$want" ] || return 1; done; }
echo "  MP-6 Overworld: $(d6_row ow)"
echo "  MP-6 Nether:    $(d6_row nether)"
if ! d6_all ow ok take config stock mode amount level; then
  echo "MP-6 VERDICT: inconclusive, the Overworld control did not pass"
elif d6_all nether ok take config stock mode amount level; then
  echo "MP-6 VERDICT: P1-3 not reproduced, Nether menu buttons and mod payload actions both work"
elif d6_all nether ok take config stock mode && d6_all nether dropped amount level; then
  echo "MP-6 VERDICT: P1-3 confirmed, Nether menu buttons work but mod payload actions are silently dropped"
else
  echo "MP-6 VERDICT: mixed, see the two rows above"
fi
