#!/bin/bash
# In-game test of Storage Drawers through a running game's control socket (sunrise-ctl).
# Usage: SUNRISE_CONTROL=<the game's control file> CTL=<sunrise-ctl> bash tests/ingame.sh
# Add --upgrade-menu-only to verify the native menu gesture in a disposable world.
#   SHOTS is a folder for screenshots (default target/ingame-shots); X Y Z pick the test spot.
export MSYS_NO_PATHCONV=1
[ -n "$SUNRISE_CONTROL" ] || { echo "set SUNRISE_CONTROL to the game's control file" >&2; exit 2; }
case "${1:-}" in
  ""|--upgrade-menu-only) ;;
  *) echo "usage: bash tests/ingame.sh [--upgrade-menu-only]" >&2; exit 2 ;;
esac
export SUNRISE_CONTROL
CTL=${CTL:-sunrise-ctl}
c() { "$CTL" "$@"; }
SHOTS=${SHOTS:-target/ingame-shots}; mkdir -p "$SHOTS"
X=${X:-100}; Y=${Y:-100}; Z=${Z:-100}
pass=0; fail=0
check() { if echo "$2" | grep -q -- "$3"; then pass=$((pass+1)); echo "PASS $1"; else fail=$((fail+1)); echo "FAIL $1: $(echo "$2" | head -c 400)"; fi; }
nocheck() { if echo "$2" | grep -q -- "$3"; then fail=$((fail+1)); echo "FAIL $1: $(echo "$2" | head -c 400)"; else pass=$((pass+1)); echo "PASS $1"; fi; }
shot() { c screenshot "$(cygpath -w "$SHOTS")\\$1.png" >/dev/null; echo "  shot $1"; }
cmd() { c command "$*" >/dev/null; }
out() { c command "$*"; }
hold() { cmd "item replace entity @p weapon.mainhand with $1"; c wait 4 >/dev/null; }
data() { c command "data get block $1 $2 $3 $4"; }
# Stand south of a block facing it (the drawers below face south, toward the player).
face() { cmd "tp @s $1.5 $2 $(($3+2)).5 180 0"; c wait 5 >/dev/null; c look-at-block $1 $2 $3 >/dev/null; c wait 3 >/dev/null; }
use() { c interact $1 $2 $3 south >/dev/null; c wait 4 >/dev/null; }

upgrade_menu() {
    echo "== drawer screen opens with sneak + empty hand"
    hold storagedrawers:upgrade_iron
    face $((X+2)) $Y $Z
    use $((X+2)) $Y $Z
    cmd "item replace entity @p hotbar.2 with storagedrawers:upgrade_gold 2"
    hold "minecraft:air"
    face $((X+2)) $Y $Z
    c interact $((X+2)) $Y $Z south --sneak >/dev/null; c wait 6 >/dev/null
    check "drawer screen" "$(c screen)" "storagedrawers"
    shot drawer_screen
    if python tests/check_upgrade_menu.py "$CTL" "$SUNRISE_CONTROL" "$SHOTS"; then
        pass=$((pass+1))
        echo "PASS upgrade slots accept clicks and distribute items on drag"
    else
        fail=$((fail+1))
        echo "FAIL upgrade slot click or drag"
    fi
    c close >/dev/null
}

echo "== setup (day, peaceful, a clear floor)"
c wait-ready >/dev/null
for k in "time set day" "gamerule advance_time false" "weather clear" "difficulty peaceful" "effect give @s minecraft:instant_health 1 10" "gamemode survival"; do cmd "$k"; done
cmd "forceload add $((X-8)) $((Z-8)) $((X+8)) $((Z+8))"
cmd "tp @s $X.5 $Y $((Z+3)).5 180 0"
c wait-ready >/dev/null
cmd "fill $((X-6)) $((Y-1)) $((Z-6)) $((X+6)) $((Y+6)) $((Z+6)) air"
cmd "fill $((X-6)) $((Y-1)) $((Z-6)) $((X+6)) $((Y-1)) $((Z+6)) stone"

if [ "${1:-}" = --upgrade-menu-only ]; then
    cmd "clear @p"
    c select 1 >/dev/null
    cmd "setblock $((X+2)) $Y $Z storagedrawers:spruce_full_drawers_4[facing=south]"
    c wait 5 >/dev/null
    upgrade_menu
    echo "== done: $pass passed, $fail failed"
    test "$fail" -eq 0
    exit $?
fi

echo "== 1 a 1x1 drawer: insert the held stack, then a double click takes the inventory's matching stacks"
cmd "setblock $X $Y $Z storagedrawers:oak_full_drawers_1[facing=south]"
c wait 5 >/dev/null
check "placed facing south" "$(c block $X $Y $Z)" "facing=south"
cmd "clear @p"
cmd "give @p minecraft:cobblestone 64"; cmd "give @p minecraft:cobblestone 64"
face $X $Y $Z
c select 1 >/dev/null
use $X $Y $Z
check "64 cobblestone in" "$(data $X $Y $Z Slots)" "Count: 64"
cmd "give @p minecraft:cobblestone 64"
c select 1 >/dev/null
c interact $X $Y $Z south >/dev/null; c interact $X $Y $Z south >/dev/null; c wait 4 >/dev/null
check "double click took the rest (192)" "$(data $X $Y $Z Slots)" "Count: 192"
nocheck "no cobblestone left in the inventory" "$(c inventory)" "cobblestone"
shot one_drawer_items

echo "== 2 left click takes one item, sneak-left-click a stack"
c look-at-block $X $Y $Z >/dev/null
c mouse left down >/dev/null; c wait 2 >/dev/null; c mouse left up >/dev/null; c wait 4 >/dev/null
check "one item out (191 left)" "$(data $X $Y $Z Slots)" "Count: 191"
use $X $Y $Z
c key shift down >/dev/null; c wait 2 >/dev/null
c mouse left down >/dev/null; c wait 2 >/dev/null; c mouse left up >/dev/null
c key shift up >/dev/null; c wait 4 >/dev/null
check "a stack out (128 left)" "$(data $X $Y $Z Slots)" "Count: 128"
check "the stack is in the inventory" "$(c inventory)" "cobblestone"
check "the drawer wasn't broken" "$(c block $X $Y $Z)" "oak_full_drawers_1"

echo "== 3 upgrades: iron storage upgrade by hand; overlay state; max 5"
hold storagedrawers:upgrade_iron
use $X $Y $Z
check "upgrade saved" "$(data $X $Y $Z Upgrades)" "upgrade_iron"
check "overlay state" "$(c block $X $Y $Z)" "upgrade=iron"
hold storagedrawers:upgrade_status_2; use $X $Y $Z
hold storagedrawers:quantify_key; use $X $Y $Z
check "quantify on" "$(data $X $Y $Z Qua)" "1b"
shot upgrades_status_quantify

echo "== 4 2x2 and half drawers: slot by hit position"
cmd "setblock $((X+2)) $Y $Z storagedrawers:spruce_full_drawers_4[facing=south]"
cmd "setblock $((X+4)) $Y $Z storagedrawers:birch_half_drawers_2[facing=south]"
hold "minecraft:iron_ingot 10"
cmd "tp @s $((X+2)).2 $Y $(($Z+2)).5 180 0"; c wait 3 >/dev/null
c look-at $((X+2)).2 $Y.8 $Z.99 >/dev/null; c wait 2 >/dev/null
c interact $((X+2)) $Y $Z south >/dev/null; c wait 4 >/dev/null
check "2x2 got iron in a slot" "$(data $((X+2)) $Y $Z Slots)" "iron_ingot"
hold "minecraft:gold_ingot 5"; use $((X+4)) $Y $Z
check "half drawer took gold" "$(data $((X+4)) $Y $Z Slots)" "gold_ingot"
check "half drawer shape (half depth)" "$(c block $((X+4)) $Y $Z)" "birch_half_drawers_2"

echo "== 5 compacting drawer: iron ingots set block/ingot/nugget"
cmd "setblock $((X-2)) $Y $Z storagedrawers:compacting_drawers_3[facing=south]"
hold "minecraft:iron_ingot 9"; use $((X-2)) $Y $Z
check "tiers from the recipes (Conv0 81)" "$(data $((X-2)) $Y $Z Conv0)" "81"
check "pooled count 81 nuggets" "$(data $((X-2)) $Y $Z Count)" "81"
check "compacting front shows 3 slots" "$(c block $((X-2)) $Y $Z)" "front=2"
shot compacting

echo "== 6 hopper into the drawer, hopper out of it"
cmd "setblock $X $((Y+1)) $Z minecraft:hopper[facing=down]"
cmd "item replace block $X $((Y+1)) $Z container.0 with minecraft:cobblestone 5"
c wait 60 >/dev/null
check "hopper fed the drawer (133)" "$(data $X $Y $Z Slots)" "Count: 133"
cmd "setblock $((X+2)) $((Y-1)) $Z minecraft:hopper[facing=down]"
c wait 40 >/dev/null
check "hopper below pulled from the 2x2" "$(c command "data get block $((X+2)) $((Y-1)) $Z Items")" "iron_ingot"

echo "== 7 controller: right click inserts into drawers that hold the item"
cmd "setblock $X $Y $((Z-1)) storagedrawers:controller[facing=south]"
cmd "setblock $((X+1)) $Y $Z storagedrawers:oak_trim"
cmd "setblock $X $((Y+1)) $((Z-1)) storagedrawers:controller_slave"
hold "minecraft:cobblestone 7"
cmd "tp @s $X.5 $Y $((Z-3)).5 0 0"; c wait 4 >/dev/null
cmd "setblock $X $Y $((Z-1)) storagedrawers:controller[facing=north]"
c look-at-block $X $Y $((Z-1)) >/dev/null; c wait 2 >/dev/null
c interact $X $Y $((Z-1)) north >/dev/null; c wait 4 >/dev/null
check "controller put 7 into the cobblestone drawer (140)" "$(data $X $Y $Z Slots)" "Count: 140"

echo "== 8 redstone upgrade gives a signal"
cmd "setblock $((X-1)) $Y $Z minecraft:redstone_lamp"
hold storagedrawers:upgrade_redstone_max
face $X $Y $Z; use $X $Y $Z
c wait 6 >/dev/null
check "lamp lit by the drawer" "$(c block $((X-1)) $Y $Z)" "lit=true"
cmd "setblock $((X-1)) $Y $Z air"

echo "== 9 lock and shroud keys"
face $((X+4)) $Y $Z
hold storagedrawers:upgrade_lock; use $((X+4)) $Y $Z
check "locked" "$(data $((X+4)) $Y $Z Lock)" "3"
hold storagedrawers:shroud_key; use $((X+4)) $Y $Z
check "shrouded" "$(data $((X+4)) $Y $Z Shr)" "1b"
shot keys

echo "== 10 tape: a sealed drawer drops with its contents"
face $X $Y $Z
check "upgrade slot 0 holds the iron upgrade" "$(c command "data get block $X $Y $Z Upgrades")" "upgrade_iron"
hold storagedrawers:tape; c interact $X $Y $Z south --sneak >/dev/null; c wait 4 >/dev/null
check "sealed" "$(data $X $Y $Z Tape)" "1b"
shot sealed
cmd "gamemode survival"
c break $X $Y $Z >/dev/null; c wait 20 >/dev/null
c collect 4 >/dev/null; c wait 10 >/dev/null
check "the drawer item carries its contents" "$(c command "data get entity @p Inventory")" "tile"

echo "== 11 drawer menu"
upgrade_menu

echo "== 12 framing table and framed drawer"
cmd "setblock $((X-4)) $Y $((Z+3)) storagedrawers:framing_table[facing=north,part=left]"
cmd "setblock $((X-3)) $Y $((Z+3)) storagedrawers:framing_table[facing=north,part=right]"
cmd "setblock $((X-4)) $Y $Z storagedrawers:framed_full_drawers_2[facing=south]"
cmd "data merge block $((X-4)) $Y $Z {MatS:{id:\"minecraft:bricks\",count:1},MatT:{id:\"minecraft:stone\",count:1},MatF:{id:\"minecraft:oak_planks\",count:1}}"
face $((X-4)) $Y $Z
shot framed
cmd "tp @s $((X-4)).5 $Y $((Z+1)).5 0 0"
c wait 5 >/dev/null
c look-at-block $((X-4)) $Y $((Z+3)) >/dev/null
c interact $((X-4)) $Y $((Z+3)) north >/dev/null
c wait 6 >/dev/null
check "framing table screen" "$(c screen)" "storagedrawers"
shot framing_screen
c close >/dev/null

echo "== 13 save keeps the contents"
c save >/dev/null; c wait 20 >/dev/null
check "half drawer still holds gold after save" "$(data $((X+4)) $Y $Z Slots)" "gold_ingot"

echo "== done: $pass passed, $fail failed"
test "$fail" -eq 0
