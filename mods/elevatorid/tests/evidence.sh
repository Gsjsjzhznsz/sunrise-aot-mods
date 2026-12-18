#!/bin/bash
# Parity evidence for rows tests/ingame.sh and tests/audit.sh don't reach. Same environment as ingame.sh.
export MSYS_NO_PATHCONV=1
CTL=${CTL:-sunrise-ctl}
c() { "$CTL" "$@"; }
# GUI clicks written for a 426x240 GUI (1280x720 at scale 3), moved to this centred 448x252 GUI.
ck() { c click-at $(( $1+11 )) $(( $2+6 )); }
SHOTS=${SHOTS:-target/ingame-shots}; mkdir -p "$SHOTS"
X=400; Y=120; Z=400
pass=0; fail=0
check() { if echo "$2" | grep -q -- "$3"; then pass=$((pass+1)); echo "PASS $1"; else fail=$((fail+1)); echo "FAIL $1: $(echo "$2" | head -c 300)"; fi; }
shot() { c screenshot "$SHOTS/$1.png" >/dev/null; echo "  shot $1"; }
cmd() { c command "$*" >/dev/null; }
say() { c command "$*"; }
w() { c wait "$1" >/dev/null; }
c wait-ready >/dev/null
for k in "time set day" "gamerule advance_time false" "weather clear" "difficulty peaceful" "effect give @s minecraft:instant_health 1 10" "gamemode creative"; do cmd "$k"; done
cmd "forceload add $((X-8)) $((Z-8)) $((X+8)) $((Z+8))"; cmd "tp @s $X.5 $((Y+1)) $((Z+2)).5"; w 60
cmd "fill $((X-6)) $((Y-1)) $((Z-6)) $((X+6)) $((Y+14)) $((Z+6)) air"
cmd "fill $((X-6)) $((Y-1)) $((Z-6)) $((X+6)) $((Y-1)) $((Z+6)) stone"

echo "== block tag"
cmd "setblock $X $Y $Z elevatorid:elevator_blue"
check "the block is in #elevatorid:elevators" "$(say "execute if block $X $Y $Z #elevatorid:elevators")" "passed"

echo "== hardness 0.8: by hand it breaks as fast as white wool (same polling)"
cmd "gamemode survival"; cmd "item replace entity @p weapon.mainhand with air"
ticks() { c status | python -c "import sys,json; d=json.load(sys.stdin); print(d.get('result',d)['ticks'])"; }
mine() { cmd "setblock $X $Y $Z $1"; cmd "tp @s $X.5 $((Y+1)) $((Z+2)).5"; w 10; c look-at block $X $Y $Z >/dev/null
  t0=$(ticks); c mouse left down >/dev/null
  for i in $(seq 80); do w 1; c block $X $Y $Z | grep -q '"minecraft:air"' && break; done
  t1=$(ticks); c mouse left up >/dev/null; echo $((t1-t0)); }
a1=$(mine elevatorid:elevator_blue); b1=$(mine white_wool); a2=$(mine elevatorid:elevator_blue); b2=$(mine white_wool)
echo "  elevator $a1 $a2, wool $b1 $b2 ticks"
python -c "import sys; sys.exit(0 if abs(min($a1,$a2)-min($b1,$b2))<=4 else 1)" && { pass=$((pass+1)); echo "PASS breaks like wool"; } || { fail=$((fail+1)); echo "FAIL hardness"; }
cmd "kill @e[type=item]"; cmd "gamemode creative"; cmd "setblock $X $Y $Z elevatorid:elevator_blue"

echo "== arriving stops the fall"
cmd "setblock $X $Y $Z elevatorid:elevator_white"; cmd "setblock $X $((Y+5)) $Z elevatorid:elevator_white"
cmd "gamemode survival"; cmd "tp @s $X.5 $((Y+1)) $Z.5"; w 10
c key space down >/dev/null; w 3; c key space up >/dev/null; w 1
check "vertical motion is 0 on arrival" "$(say "data get entity @s Motion[1]")" "data: -\?0\.0d\|data: -0\.0784"
cmd "gamemode creative"

echo "== sounds and subtitles (screenshot)"
# Needs showSubtitles:true in options.txt and an audio output (a null ALSA device does).
cmd "tp @s $X.5 $((Y+1)) $Z.5"; w 10; c key space down >/dev/null; w 3; c key space up >/dev/null; w 4
shot subtitle_teleport
cmd "setblock $((X+2)) $((Y+4)) $Z stone"; cmd "item replace entity @p weapon.mainhand with oak_planks"; cmd "tp @s $((X+2)).5 $((Y+5)) $Z.5"; w 10
c interact $X $((Y+5)) $Z up >/dev/null; w 4
check "camouflaged" "$(c block $X $((Y+5)) $Z)" "camo=true"
shot subtitle_camouflage
cmd "item replace entity @p weapon.mainhand with air"

echo "== creative tab (screenshot of its second page)"
cmd "tp @s $X.5 $((Y+1)) $((Z+2)).5 0 0"; w 5
c key e tap >/dev/null; w 10; c click-button ">" >/dev/null; w 6; c click-at 141 46 >/dev/null; w 6
shot creative_tab; check "the Elevators tab" "$(c ui)" "Elevators"; c close >/dev/null; w 4

echo "== map colours (screenshot of a map over all 16)"
i=0; for col in white orange magenta light_blue yellow lime pink gray light_gray cyan purple blue brown green red black; do
  cmd "fill $((X-6+i%4*3)) $((Y-1)) $((Z-6+i/4*3)) $((X-4+i%4*3)) $((Y-1)) $((Z-4+i/4*3)) elevatorid:elevator_$col"; i=$((i+1)); done
cmd "fill $((X-6)) $Y $((Z-6)) $((X+6)) $((Y+14)) $((Z+6)) air"; cmd "fill $((X+7)) $((Y-1)) $((Z-6)) $((X+9)) $((Y-1)) $((Z+6)) red_wool"
cmd "tp @s $X.5 $((Y+3)) $Z.5 0 -90"; c fly on >/dev/null; cmd "clear @s"; c hotbar 1 >/dev/null; cmd "item replace entity @p weapon.mainhand with map"; w 6
c mouse right click >/dev/null; w 5; c hotbar 2 >/dev/null; w 200; cmd "tp @s $X.5 $((Y+3)) $Z.5 0 40"; w 20; shot map_colours

echo "== mobSpawn = false (default): mobs spawn on a dark stone pad, not on a dark elevator pad"
c fly off >/dev/null
box() { cmd "fill $((X-7)) $((Y-1)) $(($1-1)) $((X+7)) $((Y+4)) $(($1+13)) stone"; cmd "fill $((X-6)) $((Y-1)) $(($1)) $((X+6)) $((Y-1)) $(($1+12)) $2"; cmd "fill $((X-6)) $Y $(($1)) $((X+6)) $((Y+3)) $(($1+12)) air"; }
box $((Z-6)) elevatorid:elevator_white; box $((Z+9)) stone
cmd "forceload add $((X-8)) $((Z+8)) $((X+8)) $((Z+22))"
say "gamerule spawn_monsters"; say "gamerule do_mob_spawning"; cmd "gamerule spawn_monsters true"; cmd "time set midnight"; cmd "difficulty normal"; cmd "gamemode creative"; cmd "kill @e[type=!player]"; cmd "tp @s $((X+40)).5 $((Y+2)) $((Z+7)).5"
for i in $(seq 60); do w 100; cmd "kill @e[type=!player,distance=52..]"; say "execute if entity @e[type=!player,type=!item,x=$((X-6)),y=$Y,z=$((Z+9)),dx=12,dy=3,dz=12]" | grep -q passed && break; done
check "the stone pad has mobs" "$(say "execute if entity @e[type=!player,type=!item,x=$((X-6)),y=$Y,z=$((Z+9)),dx=12,dy=3,dz=12]")" "passed"
check "the elevator pad has none" "$(say "execute if entity @e[type=!player,type=!item,x=$((X-6)),y=$Y,z=$((Z-6)),dx=12,dy=3,dz=12]")" "failed"
cmd "kill @e[type=!player]"; cmd "difficulty peaceful"; cmd "gamemode creative"
echo "== result: $pass passed, $fail failed"
