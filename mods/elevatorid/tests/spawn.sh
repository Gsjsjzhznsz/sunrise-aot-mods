#!/bin/bash
# Mob spawning on elevators (mobSpawn as configured): two sealed dark boxes, one floored with elevators, one with stone.
c() { "$CTL" "$@"; }
cmd() { c command "$*" >/dev/null; }
say() { c command "$*"; }
w() { c wait "$1" >/dev/null; }
X=600; Y=120; Z=600; B=640
c wait-ready >/dev/null
for k in "time set day" "gamerule advance_time false" "difficulty peaceful" "gamemode creative"; do cmd "$k"; done
cmd "forceload add 580 560 660 660"; cmd "tp @s $X.5 $((Y+3)) $Z.5"; w 60
box() { cmd "fill $((B-7)) $((Y-1)) $(($1-7)) $((B+7)) $((Y+4)) $(($1+7)) stone"; cmd "fill $((B-6)) $((Y-1)) $(($1-6)) $((B+6)) $((Y-1)) $(($1+6)) $2"; cmd "fill $((B-6)) $Y $(($1-6)) $((B+6)) $((Y+3)) $(($1+6)) air"; }
box $Z elevatorid:elevator_white; box $((Z-20)) stone
cmd "kill @e[type=!player]"; cmd "time set midnight"; cmd "difficulty normal"; cmd "tp @s $X.5 $((Y+3)) $((Z-10)).5"
for i in $(seq 30); do w 100; cmd "kill @e[type=!player,distance=70..]"; done
inbox() { say "execute if entity @e[type=!player,type=!item,x=$((B-6)),y=$Y,z=$(($1-6)),dx=12,dy=3,dz=12]" | grep -o 'Test [a-z]*'; }
echo "mobSpawn=$(grep -o 'mobSpawn = [a-z]*' "$CFG" 2>/dev/null) elevator box: $(inbox $Z) stone box: $(inbox $((Z-20)))"
cmd "kill @e[type=!player]"; cmd "difficulty peaceful"; cmd "time set day"
