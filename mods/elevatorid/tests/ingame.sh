#!/bin/bash
# In-game test of Elevator on Sunrise Dev ba1f24e, through a running game's control socket (sunrise-ctl), with
# elevatorid among the game's mods.
# Usage: SUNRISE_CONTROL=<the game's control file> CTL=<sunrise-ctl> bash tests/ingame.sh
#   CTL defaults to sunrise-ctl on PATH; SHOTS is a folder for screenshots (default target/ingame-shots);
#   X Y Z pick the test spot; NOFENCE=1 skips the fence step; USEXP=1 runs the useXP step.
export MSYS_NO_PATHCONV=1
[ -n "$SUNRISE_CONTROL" ] || { echo "set SUNRISE_CONTROL to the game's control file" >&2; exit 2; }
export SUNRISE_CONTROL
CTL=${CTL:-sunrise-ctl}
c() { "$CTL" "$@"; }
SHOTS=${SHOTS:-target/ingame-shots}; mkdir -p "$SHOTS"
X=${X:-200}; Y=${Y:-120}; Z=${Z:-200}
pass=0; fail=0
check() { if echo "$2" | grep -q -- "$3"; then pass=$((pass+1)); echo "PASS $1"; else fail=$((fail+1)); echo "FAIL $1: $(echo "$2" | head -c 300)"; fi; }
nocheck() { if echo "$2" | grep -q -- "$3"; then fail=$((fail+1)); echo "FAIL $1: $(echo "$2" | head -c 300)"; else pass=$((pass+1)); echo "PASS $1"; fi; }
shot() { c screenshot "$(cygpath -w "$SHOTS")\\$1.png" >/dev/null; echo "  shot $1"; }
cmd() { c command "$*" >/dev/null; }
# The player's feet y, to 2 decimals.
feet() { c state | python -c "import sys,json; d=json.load(sys.stdin); p=d.get('player',d).get('position'); print('%.2f' % (p[1] if isinstance(p,list) else p['y']))" | tr -d '\r'; }
near() { python -c "import sys; sys.exit(0 if abs(float('$2')-float('$3'))<=${4:-0.1} else 1)" && { pass=$((pass+1)); echo "PASS $1 ($2)"; } || { fail=$((fail+1)); echo "FAIL $1: y $2, want $3"; }; }
on() { cmd "tp @s $X.5 $(($1+1)) $Z.5"; c wait 10 >/dev/null; }
jump() { c key space down >/dev/null; c wait 3 >/dev/null; c key space up >/dev/null; c wait 10 >/dev/null; }
sneak() { c key shift down >/dev/null; c wait 3 >/dev/null; c key shift up >/dev/null; c wait 10 >/dev/null; }
hold_item() { cmd "item replace entity @p weapon.mainhand with $1"; c wait 4 >/dev/null; }

echo "== setup (day, peaceful, an empty column)"
c wait-ready >/dev/null
for k in "time set day" "gamerule advance_time false" "weather clear" "difficulty peaceful" "effect give @s minecraft:instant_health 1 10" "gamemode creative"; do cmd "$k"; done
cmd "forceload add $((X-4)) $((Z-4)) $((X+4)) $((Z+4))"
cmd "tp @s $X.5 $((Y+1)) $Z.5"; c wait 60 >/dev/null
cmd "fill $((X-3)) $((Y-1)) $((Z-3)) $((X+3)) $((Y+20)) $((Z+3)) air"
cmd "fill $((X-3)) $((Y-1)) $((Z-3)) $((X+3)) $((Y-1)) $((Z+3)) stone"
cmd "setblock $X $Y $Z elevatorid:elevator_white"
cmd "setblock $X $((Y+5)) $Z elevatorid:elevator_white"
cmd "setblock $X $((Y+10)) $Z elevatorid:elevator_red"
# Something to stand on beside the upper two, to click their tops from (the player falls in creative too).
cmd "setblock $((X+2)) $((Y+4)) $Z stone"; cmd "setblock $((X+2)) $((Y+9)) $Z stone"
cmd "gamemode survival"
check "elevators placed" "$(c block $X $((Y+5)) $Z)" "elevatorid:elevator_white"

echo "== 1 jump goes up to the next elevator, sneak goes down"
on $Y; jump
near "up one" "$(feet)" "$((Y+6))"
jump
near "up to the red one (colours mix by default)" "$(feet)" "$((Y+11))"
sneak
near "down one" "$(feet)" "$((Y+6))"
sneak
near "down to the bottom" "$(feet)" "$((Y+1))"

echo "== 2 a solid block on top bars an elevator; glass doesn't"
cmd "setblock $X $((Y+6)) $Z stone"
on $Y; jump
near "skips the blocked one" "$(feet)" "$((Y+11))"
cmd "setblock $X $((Y+6)) $Z glass"
sneak
near "glass on top doesn't bar it" "$(feet)" "$((Y+6)).0" 0.1
cmd "setblock $X $((Y+6)) $Z packed_ice"
on $Y; jump
near "packed ice on top bars it" "$(feet)" "$((Y+11))"
cmd "setblock $X $((Y+6)) $Z air"
# An elevator on top, camouflaged as glass: its full collision cube bars the one below.
cmd "gamemode creative"
cmd "setblock $X $((Y+6)) $Z elevatorid:elevator_white"
hold_item "minecraft:glass"
c tp $((X+2)).5 $((Y+5)) $Z.5 >/dev/null; c wait 5 >/dev/null
c interact $X $((Y+6)) $Z east >/dev/null; c wait 5 >/dev/null
check "glass camouflage applied on top" "$(c command "data get block $X $((Y+6)) $Z held_id")" "glass"
cmd "gamemode survival"
on $Y; jump
near "a glass-camouflaged elevator on top bars it" "$(feet)" "$((Y+7))"
cmd "setblock $X $((Y+6)) $Z air"

echo "== 3 camouflage: a slab makes a half-height elevator you arrive on"
cmd "gamemode creative"
c tp $((X+2)).5 $((Y+5)) $Z.5 >/dev/null; c wait 5 >/dev/null
hold_item "minecraft:oak_slab"
c look-at-block $X $((Y+5)) $Z >/dev/null
c interact $X $((Y+5)) $Z up >/dev/null; c wait 5 >/dev/null
check "camo=true" "$(c block $X $((Y+5)) $Z)" "camo=true"
check "held_id is a bottom oak slab" "$(c command "data get block $X $((Y+5)) $Z held_id")" "oak_slab"
check "the slab wasn't used up" "$(c inventory)" "oak_slab"
cmd "gamemode survival"
on $Y; jump
near "arrive on the slab (y+5.5)" "$(feet)" "$((Y+5)).5" 0.05
shot camo_slab
cmd "gamemode creative"

echo "== 4 camouflage light and signal"
hold_item "minecraft:glowstone"
c tp $((X+2)).5 $((Y+10)) $Z.5 >/dev/null; c wait 5 >/dev/null
c interact $X $((Y+10)) $Z up >/dev/null; c wait 5 >/dev/null
check "glowstone gives light 15" "$(c block $X $((Y+10)) $Z)" "light=15"
hold_item "minecraft:redstone_block"
cmd "setblock $((X+1)) $Y $Z minecraft:redstone_lamp"
c tp $((X+2)).5 $((Y+1)) $((Z+1)).5 >/dev/null; c wait 5 >/dev/null
c interact $X $Y $Z up >/dev/null; c wait 6 >/dev/null
check "a redstone block camouflage lights the lamp" "$(c block $((X+1)) $Y $Z)" "lit=true"
check "and gives no light of its own" "$(c block $X $Y $Z)" "light=0"
shot camo_redstone

echo "== 5 sneak-click with an empty hand takes it off"
cmd "item replace entity @p weapon.mainhand with air"; c wait 3 >/dev/null
c interact $X $Y $Z up --sneak >/dev/null; c wait 6 >/dev/null
check "camo=false" "$(c block $X $Y $Z)" "camo=false"
check "the lamp goes out" "$(c block $((X+1)) $Y $Z)" "lit=false"

if [ -z "$NOFENCE" ]; then  # NOFENCE=1 skips it on a build from before 4d8f083
echo "== 5b a fence camouflage connects to the fence beside it (updateShape)"
cmd "gamemode creative"
cmd "setblock $((X-1)) $((Y+5)) $Z minecraft:oak_fence"
hold_item "minecraft:oak_fence"
c tp $((X+2)).5 $((Y+5)) $Z.5 >/dev/null; c wait 5 >/dev/null
c interact $X $((Y+5)) $Z up >/dev/null; c wait 6 >/dev/null
check "placed: the fence camouflage joins west" "$(c command "data get block $X $((Y+5)) $Z held_id")" 'west: .\?"true'
cmd "setblock $X $((Y+5)) $((Z+1)) minecraft:oak_fence"; c wait 6 >/dev/null
check "a fence put beside it later: joins south too" "$(c command "data get block $X $((Y+5)) $Z held_id")" 'south: .\?"true'
shot camo_fence
cmd "setblock $((X-1)) $((Y+5)) $Z air"; cmd "setblock $X $((Y+5)) $((Z+1)) air"
fi

echo "== 5c looks: grass, leaves and stained glass camouflage (screenshot beside the real blocks)"
cmd "gamemode creative"
LX=$((X+20))
cmd "forceload add $((LX-6)) $((Z-6)) $((LX+6)) $((Z+6))"; c wait 40 >/dev/null
cmd "fill $((LX-6)) $((Y-1)) $((Z-6)) $((LX+6)) $((Y-1)) $((Z+6)) stone"
c tp $LX.5 $Y $Z.5 >/dev/null; c wait 20 >/dev/null
for pair in "-4 grass_block" "0 oak_leaves" "4 red_stained_glass"; do
  set -- $pair
  cmd "setblock $((LX+$1)) $Y $((Z-2)) elevatorid:elevator_white"
  hold_item "minecraft:$2"
  c tp $((LX+$1)).5 $Y $((Z-1)).5 >/dev/null; c wait 5 >/dev/null
  c interact $((LX+$1)) $Y $((Z-2)) up >/dev/null; c wait 5 >/dev/null
  check "$2 camouflage applied" "$(c command "data get block $((LX+$1)) $Y $((Z-2)) held_id")" "$2"
done
# The real block beside each.
cmd "setblock $((LX-3)) $Y $((Z-2)) grass_block"; cmd "setblock $((LX+1)) $Y $((Z-2)) oak_leaves[persistent=true]"
cmd "setblock $((LX+3)) $Y $((Z-2)) red_stained_glass"
cmd "item replace entity @p weapon.mainhand with air"
cmd "tp @s $LX.5 $((Y+1)) $((Z+3)).5 facing $LX.5 $Y.5 $((Z-2)).5"; c wait 260 >/dev/null
shot camo_tint

echo "== 5d the camouflage's particles when it breaks (screenshot)"
cmd "setblock $LX $Y $((Z-2)) air"; cmd "setblock $LX $Y $((Z-2)) elevatorid:elevator_white"
hold_item "minecraft:redstone_block"; c tp $LX.5 $Y $((Z-1)).5 >/dev/null; c wait 5 >/dev/null
c interact $LX $Y $((Z-2)) up >/dev/null; c wait 6 >/dev/null
cmd "item replace entity @p weapon.mainhand with air"
cmd "tp @s $LX.5 $Y $((Z+1)).5 facing $LX.5 $Y.5 $((Z-2)).5"; c wait 220 >/dev/null
cmd "setblock $LX $Y $((Z-2)) air destroy"; c wait 2 >/dev/null
shot camo_particles

echo "== 6 the options screen opens with an empty hand"
cmd "item replace entity @p weapon.mainhand with air"
c tp $((X+2)).5 $((Y+1)) $((Z+1)).5 >/dev/null; c wait 5 >/dev/null
c interact $X $Y $Z up >/dev/null; c wait 6 >/dev/null
check "a menu is open" "$(c screen)" "elevatorid\|Elevator\|container"
shot options
c close >/dev/null; c wait 3 >/dev/null

echo "== 7 useXP: a ride with no XP is refused (needs useXP=true in config/elevatorid-common.toml)"
if [ -n "$USEXP" ]; then
  cmd "gamemode survival"; cmd "xp set @s 0 points"; cmd "xp set @s 0 levels"
  on $Y; jump
  near "no XP: stays" "$(feet)" "$((Y+1))"
  check "the action bar says why" "$(c messages)" "missing_xp\|experience\|XP"
  cmd "xp set @s 5 points"; jump
  near "with XP: goes" "$(feet)" "$((Y+5)).5" 0.05
  check "1 point taken" "$(c state)" "\"xp\""
fi

cmd "gamemode creative"
echo "== result: $pass passed, $fail failed"
[ "$fail" = 0 ]
