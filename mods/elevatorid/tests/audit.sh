#!/bin/bash
# The features tests/ingame.sh doesn't reach, for PARITY.md. Same environment as ingame.sh (SUNRISE_CONTROL, CTL).
# Run PHASE=1 in a fresh world with default options, quit, write config/elevatorid-common.toml with
#   sameColor = true, range = 6, activationRange = 2, precisionTarget = false, mobSpawn = true,
#   resetPitchNormal = true, resetPitchDirectional = false, useXP = true, XPPointsAmount = 3
# and run PHASE=2 in the same world. Expects a 1280x720 window (GUI scale 3) for the options screen's clicks.
export MSYS_NO_PATHCONV=1
CTL=${CTL:-sunrise-ctl}
c() { "$CTL" "$@"; }
# GUI clicks written for a 426x240 GUI (1280x720 at scale 3), moved to this centred 448x252 GUI.
ck() { c click-at $(( $1+11 )) $(( $2+6 )); }
SHOTS=${SHOTS:-target/ingame-shots}; mkdir -p "$SHOTS"
X=300; Y=120; Z=300
pass=0; fail=0
ok() { pass=$((pass+1)); echo "PASS $1"; }
no() { fail=$((fail+1)); echo "FAIL $1: $(echo "$2" | head -c 300)"; }
check() { if echo "$2" | grep -q -- "$3"; then ok "$1"; else no "$1" "$2"; fi; }
nocheck() { if echo "$2" | grep -q -- "$3"; then no "$1" "$2"; else ok "$1"; fi; }
shot() { c screenshot "$SHOTS/$1.png" >/dev/null; echo "  shot $1"; }
cmd() { c command "$*" >/dev/null; }
w() { c wait "$1" >/dev/null; }
# What a command says back.
say() { c command "$*"; }
data() { c command "data get entity @s $1" | grep -o 'entity data: [^"]*' | tail -1; }
feet() { c state | python -c "import sys,json; d=json.load(sys.stdin); p=d.get('player',d).get('position'); print('%.2f' % (p[1] if isinstance(p,list) else p['y']))"; }
near() { python -c "import sys; sys.exit(0 if abs(float('$2')-float('$3'))<=0.1 else 1)" && ok "$1 ($2)" || no "$1" "y $2, want $3"; }
tpat() { cmd "tp @s $1 $2 $3 ${4:-180} ${5:-0}"; w 10; }
jump() { c key space down >/dev/null; w 3; c key space up >/dev/null; w 10; }
sneak() { c key shift down >/dev/null; w 3; c key shift up >/dev/null; w 10; }
hold_item() { cmd "item replace entity @p weapon.mainhand with $1"; w 4; }
block() { c block "$@"; }
open_options() { hold_item air; tpat $((X+2)).5 $(($1+1)) $Z.5; c interact $X $1 $Z up >/dev/null; w 8; }
column() { for i in "$@"; do set -- $i; cmd "setblock $X $((Y+$1)) $Z elevatorid:elevator_$2"; done; }

c wait-ready >/dev/null
for k in "time set day" "gamerule advance_time false" "weather clear" "difficulty peaceful" "effect give @s minecraft:instant_health 1 10"; do cmd "$k"; done
cmd "gamemode creative"
cmd "forceload add $((X-6)) $((Z-6)) $((X+6)) $((Z+6))"; w 40
tpat $((X+2)).5 $((Y+1)) $Z.5; w 40

if [ "$PHASE" = 1 ]; then
cmd "fill $((X-4)) $((Y-1)) $((Z-4)) $((X+4)) $((Y+14)) $((Z+4)) air"
cmd "fill $((X-4)) $((Y-1)) $((Z-4)) $((X+4)) $((Y-1)) $((Z+4)) stone"

echo "== recipes and drops"
missing=""
for col in white orange magenta light_blue yellow lime pink gray light_gray cyan purple blue brown green red black; do
  for r in elevator redye; do
    say "recipe take @s elevatorid:${r}_$col" >/dev/null
    say "recipe give @s elevatorid:${r}_$col" | grep -q "Unlocked 1 recipe" || missing="$missing ${r}_$col"
  done
done
[ -z "$missing" ] && ok "32 recipes load (craft and redye)" || no "recipes" "$missing"
check "the item tag holds the elevators" "$(say "clear @s #elevatorid:elevators 0"; hold_item elevatorid:elevator_cyan; say "clear @s #elevatorid:elevators 0")" "Found 1 matching"
hold_item air
cmd "setblock $X $Y $Z elevatorid:elevator_lime"; w 5; cmd "setblock $X $Y $Z air destroy"; w 2
check "a destroyed elevator drops itself" "$(say "execute if entity @e[type=item,nbt={Item:{id:\"elevatorid:elevator_lime\"}}]")" "Test passed"
cmd "kill @e[type=item]"

echo "== camouflage refused: no collision, another elevator"
column "0 white"
for item in torch elevatorid:elevator_red barrier; do
  hold_item $item; tpat $((X+2)).5 $((Y+1)) $Z.5; c interact $X $Y $Z up >/dev/null; w 6
  check "$item is not taken" "$(block $X $Y $Z)" "camo=false"
  c close >/dev/null; w 3
  cmd "setblock $X $((Y+1)) $Z air"
done

hold_item furnace; tpat $((X+2)).5 $((Y+1)) $Z.5; c interact $X $Y $Z up >/dev/null; w 6
check "a furnace is taken, as in Java" "$(say "data get block $X $Y $Z held_id")" "minecraft:furnace"
cmd "setblock $X $Y $Z air"; column "0 white"

echo "== placement state: a log takes the clicked side's axis"
hold_item oak_log; tpat $((X+2)).5 $Y $Z.5 90; c interact $X $Y $Z east >/dev/null; w 6
check "oak log lies along x" "$(say "data get block $X $Y $Z held_id")" 'axis: .\?"x'

echo "== redstone wire (a new wire joined to the elevator on its west says west=side)"
cmd "setblock $X $Y $Z air"; column "0 white"
cmd "setblock $((X+1)) $Y $Z redstone_wire"; w 5
check "wire joins a plain elevator" "$(block $((X+1)) $Y $Z)" "west=side"
cmd "setblock $((X+1)) $Y $Z air"
hold_item stone; tpat $((X+2)).5 $((Y+1)) $((Z+2)).5; c interact $X $Y $Z up >/dev/null; w 6
check "stone camouflage applied" "$(block $X $Y $Z)" "camo=true"
cmd "setblock $((X+1)) $Y $Z redstone_wire"; w 5
check "wire does not join a stone camouflage" "$(block $((X+1)) $Y $Z)" "west=none"
cmd "setblock $((X+1)) $Y $Z air"

echo "== options screen: directional, facing, hide arrow, remove camouflage"
column "5 white"; cmd "setblock $((X+2)) $((Y+4)) $Z stone"
open_options $((Y+5))
# The facing buttons turn with the player's look: face north.
cmd "tp @s $((X+2)).5 $((Y+6)) $Z.5 180 0"; w 4
ck 129 103 >/dev/null; w 8
check "Directional ticks" "$(block $X $((Y+5)) $Z)" "directional=true"
shot options_directional
ck 263 140 >/dev/null; w 8
check "the bottom facing button turns it south" "$(block $X $((Y+5)) $Z)" "facing=south"
ck 129 128 >/dev/null; w 8
check "Hide arrow" "$(block $X $((Y+5)) $Z)" "show_arrow=false"
ck 129 128 >/dev/null; w 8
check "and shows it again" "$(block $X $((Y+5)) $Z)" "show_arrow=true"
c close >/dev/null; w 4

echo "== directional arrival: turned south, view levelled"
column "0 white"; cmd "setblock $X $Y $Z air"; column "0 white"
cmd "gamemode survival"
tpat $X.5 $((Y+1)) $Z.5 90 30; jump
near "rode up" "$(feet)" "$((Y+6))"
check "faces south, level" "$(data Rotation)" "\[-\?0\.0f, -\?0\.0f\]"
sneak
check "a plain elevator keeps yaw and pitch" "$(cmd "tp @s $X.5 $((Y+6)) $Z.5 90 30"; w 10; sneak; data Rotation)" "\[90\.0f, 30\.0f\]"

echo "== a spectator does not ride"
cmd "gamemode spectator"; tpat $X.5 $((Y+1)) $Z.5; sneak
nocheck "no teleport up" "$(c state; jump; feet)" "^$((Y+6))\."
cmd "gamemode creative"

echo "== remove camouflage button; then a slab to find again after the restart"
hold_item oak_slab; tpat $((X+2)).5 $((Y+6)) $Z.5; c interact $X $((Y+5)) $Z up >/dev/null; w 6
check "camouflaged" "$(block $X $((Y+5)) $Z)" "camo=true"
open_options $((Y+5)); ck 170 155 >/dev/null; w 8
check "Remove camouflage" "$(block $X $((Y+5)) $Z)" "camo=false"
c close >/dev/null; w 4
hold_item oak_slab; tpat $((X+2)).5 $((Y+6)) $Z.5; c interact $X $((Y+5)) $Z up >/dev/null; w 6
check "slab again" "$(say "data get block $X $((Y+5)) $Z held_id")" "oak_slab"
fi

if [ "$PHASE" = 2 ]; then
echo "== the camouflage after a restart"
check "held_id saved" "$(say "data get block $X $((Y+5)) $Z held_id")" "oak_slab"
cmd "setblock $((X+2)) $((Y+4)) $Z stone"
cmd "gamemode survival"
cmd "xp set @s 0 levels"; cmd "xp set @s 0 points"

echo "== useXP, XPPointsAmount = 3"
tpat $X.5 $((Y+1)) $Z.5; jump
near "no XP: stays" "$(feet)" "$((Y+1))"
check "the action bar says why" "$(c messages)" "XP"
cmd "xp set @s 5 points"; tpat $X.7 $((Y+1)) $Z.3 90 30; jump
near "with XP: rides, onto the saved slab" "$(feet)" "$((Y+5)).5"
check "3 points taken" "$(say "xp query @s points")" "has 2 "
check "precisionTarget = false keeps x and z" "$(data Pos)" "$X\.69999[0-9]*d\|$X\.7d\|$X\.70"
check "resetPitchDirectional = false keeps the pitch (turned south)" "$(data Rotation)" "\[-\?0\.0f, 30\.0f\]"
cmd "xp set @s 100 levels"

echo "== sameColor, range = 6"
cmd "fill $X $Y $Z $X $((Y+12)) $Z air"
column "0 white" "3 red" "5 white"
tpat $X.5 $((Y+1)) $Z.5; jump
near "sameColor skips the red one" "$(feet)" "$((Y+6))"
tpat $X.5 $((Y+1)) $Z.5 90 30; jump
check "resetPitchNormal = true levels the view" "$(data Rotation)" "\[90\.0f, 0\.0f\]"
cmd "fill $X $Y $Z $X $((Y+12)) $Z air"
column "0 white" "8 white"
tpat $X.5 $((Y+1)) $Z.5; jump
near "range = 6: one 8 up is out of reach" "$(feet)" "$((Y+1))"

echo "== activationRange = 2 (the block at the feet and the one below are searched, as in Java)"
cmd "fill $X $Y $Z $X $((Y+12)) $Z air"
column "0 white" "6 white"
cmd "setblock $X $((Y+1)) $Z glass"
tpat $X.5 $((Y+2)) $Z.5; jump
near "a block between: no ride" "$(feet)" "$((Y+2))"
cmd "setblock $X $((Y+1)) $Z air"
tpat $X.5 $((Y+1)) $Z.5; jump
near "standing on it: rides" "$(feet)" "$((Y+7))"
echo "== mobSpawn = true: sealed dark boxes floored with elevators and with stone"
cmd "gamemode creative"
box() { cmd "fill $((X-7)) $((Y-1)) $(($1-1)) $((X+7)) $((Y+4)) $(($1+13)) stone"; cmd "fill $((X-6)) $((Y-1)) $(($1)) $((X+6)) $((Y-1)) $(($1+12)) $2"; cmd "fill $((X-6)) $Y $(($1)) $((X+6)) $((Y+3)) $(($1+12)) air"; }
box $((Z+9)) elevatorid:elevator_white; box $((Z+25)) stone
cmd "forceload add $((X-8)) $((Z+8)) $((X+8)) $((Z+38))"
count() { say "execute if entity @e[type=!player,type=!item,x=$((X-6)),y=$Y,z=$1,dx=12,dy=3,dz=12]"; }
cmd "kill @e[type=!player]"; cmd "time set midnight"; cmd "difficulty normal"; cmd "tp @s $((X+40)).5 $((Y+2)) $((Z+24)).5"
# Mobs far off would fill the monster cap: cleared every 5 s.
for i in $(seq 60); do w 100; cmd "kill @e[type=!player,distance=52..]"; count $((Z+9)) | grep -q passed && count $((Z+25)) | grep -q passed && break; done
echo "  elevator pad: $(count $((Z+9)) | grep -o 'Test [a-z]*')  stone pad: $(count $((Z+25)) | grep -o 'Test [a-z]*')"
check "the elevator pad has mobs" "$(count $((Z+9)))" "passed"
cmd "kill @e[type=!player]"; cmd "difficulty peaceful"; cmd "time set day"
fi

cmd "gamemode creative"
echo "== result: $pass passed, $fail failed"
