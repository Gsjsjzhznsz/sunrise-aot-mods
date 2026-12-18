# shellcheck shell=bash disable=SC2086
# MP-3: two players order different crafts at the same time, and both watch one CPU run and finish.

[ "$MP_CLIENTS" -ge 2 ] || { skip "MP-3 needs two clients"; return 0; }

mpc_cpus(){ ae2say ae2debug cpus 185 100 1; }
mpc_busy(){ mpc_cpus | sed -n 's/.* busy=\([01]\) .*/\1/p' | paste -sd' '; }
mpc_chest(){ mp_data 184 100 3 Items; }
mpc_open_cpu(){ mp_use $1 $2 $3 186 100 1; }

section "MP-3: fixture, two crafting CPUs and a provider pushing into a chest"
as 1
cmd "gamemode creative"
pad 180 -4 196 12 100
goto 190 101 8
me_network 184 100 0
cmd "setblock 186 100 1 ae2:1k_crafting_storage"
cmd "setblock 184 100 2 ae2:1k_crafting_storage"
mp_bus_cell 185 100 1 4=ae2:terminal
mp_bus_cell 185 100 2 5=ae2:terminal
cmd "setblock $ME_PORT ae2:pattern_provider"
cmd "setblock 184 100 3 minecraft:chest"
w 30
me_online "MP-3: the pattern provider is online" $ME_PORT
put_pattern "$ME_PORT" 0 "1*minecraft:oak_log" "4*minecraft:oak_planks"
put_pattern "$ME_PORT" 1 "1*minecraft:birch_log" "4*minecraft:birch_planks"
me_insert minecraft:oak_log 4 || no "MP-3: oak logs went into storage" "$(me_iface_items)"
me_insert minecraft:birch_log 4 || no "MP-3: birch logs went into storage" "$(me_iface_items)"
eventually "MP-3: the grid has two idle CPUs" 10 10 "^0 0$" mpc_busy
for n in 1 2; do as $n; cmd "gamemode creative"; cmd "clear @s"; done

section "MP-3: both players order at the same time"
as 1; mp_part_open 185 100 1 west
as 2; mp_part_open 185 100 2 east
as 1; mp_term_click 3
same "mp1 gets the amount screen for oak planks" "$(mp_title)" "Select Amount"
as 2; mp_term_click 1
same "mp2 gets the amount screen for birch planks" "$(mp_title)" "Select Amount"
as 1; mp_craft_next
check "mp1's plan is ready" "$(mp_title)" "Crafting Plan"
as 2; mp_craft_next
check "mp2's plan is ready" "$(mp_title)" "Crafting Plan"
shot mp3-plan
as 1
check "mp1 keeps its plan while mp2 plans" "$(mp_title)" "Crafting Plan"
shot mp3-plan
mp_over "the two plans on screen differ" "$(mp_diff "$(mp_png mp3-plan)" "$EVIDENCE_STEM-p2-mp3-plan.png" 148 40 386 220)" 50
mp_craft_start
eventually "mp1's job pushes its oak log to the chest" 10 10 "minecraft:oak_log" mpc_chest
nocheck "no birch log was pushed for mp1's order" "$(mpc_chest)" "birch_log"
same "one CPU is busy" "$(mpc_busy | tr ' ' '\n' | grep -c 1)" 1
as 2; mp_craft_start
eventually "mp2's job pushes its birch log to the chest" 10 10 "minecraft:birch_log" mpc_chest
eventually "both CPUs are busy" 6 10 "^1 1$" mpc_busy
for n in 1 2; do as $n; mp_close; done

section "MP-3: both players watch one CPU, which finishes for both"
as 1; mpc_open_cpu 188.5 100 1.5
as 2; mpc_open_cpu 186.5 100 3.5
for n in 1 2; do
  as $n
  same "mp$n has the CPU screen open" "$(mp_kind)" container
  shot mp3-cpu-busy
done
as 1
cmd "item replace block $ME_PORT container.9 with minecraft:oak_planks 4"
cmd "item replace block $ME_PORT container.10 with minecraft:birch_planks 4"
eventually "both jobs end" 20 10 "^0 0$" mpc_busy
w 20
for n in 1 2; do
  as $n
  same "mp$n's CPU screen is still open" "$(mp_kind)" container
  shot mp3-cpu-idle
  mp_over "mp$n's open CPU screen drops the finished job" "$(mp_diff "$(mp_png mp3-cpu-busy)" "$(mp_png mp3-cpu-idle)" 140 40 394 230)" 100
  mp_close
done
as 1
same "the network holds the 4 oak planks" "$(me_count minecraft:oak_planks)" 4
same "the network holds the 4 birch planks" "$(me_count minecraft:birch_planks)" 4
