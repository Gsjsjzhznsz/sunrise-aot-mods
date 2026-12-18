# shellcheck shell=bash disable=SC2086
# MP-7: one Reaction Chamber and one Quantum Computer seen and used by two players.

[ "$MP_CLIENTS" -ge 2 ] || { skip "MP-7 needs two clients"; return 0; }

# Sets OX OY from the chamber's first container slot; its tank gauges are at x 9 (input) and 151 (output).
mpa_chamber_open(){ mp_use "$1" "$2" "$3" 365 100 3; mp_origin 100000 42 24; }
mpa_gauges(){
  shot "$1" >/dev/null
  echo "$(mp_fluid_px "$(mp_png "$1")" water $((OX + 9)) $((OY + 21)) $((OX + 25)) $((OY + 79))) $(mp_fluid_px "$(mp_png "$1")" lava $((OX + 151)) $((OY + 21)) $((OX + 167)) $((OY + 79)))"
}
mpa_fill(){ cmd "data merge block 365 100 3 {fluids:[{Fluid:\"minecraft:$1\",Amount:$2},{Fluid:\"minecraft:$3\",Amount:$4}]}"; w 15; }
mpa_both_gauges(){ local w l; read -r w l <<< "$(mpa_gauges "$1")"; [ "$w" -gt 500 ] && [ "$l" -gt 500 ] && echo drawn || echo "water $w lava $l"; }

section "MP-7: fixture, a Reaction Chamber on the network"
as 1
cmd "gamemode creative"
pad 360 -4 374 12 100
goto 370 101 8
me_network 364 100 0
cmd "setblock $ME_PORT advanced_ae:reaction_chamber[facing=south]"
w 30
me_online "MP-7: the Reaction Chamber is online" $ME_PORT
for n in 1 2; do as $n; cmd "gamemode creative"; cmd "clear @s"; done

section "MP-7: both players get the tank gauges"
as 1; mpa_chamber_open 365.5 100 5.5
check "mp1 has the chamber open" "$(mp_title)" "Reaction Chamber"
as 2; mpa_chamber_open 367.5 100 3.5
check "mp2 has the chamber open" "$(mp_title)" "Reaction Chamber"
for n in 1 2; do as $n; same "mp$n's gauges start empty" "$(mpa_gauges mp7-empty)" "0 0"; done
mpa_fill lava 8000 water 8000
for n in 1 2; do as $n; eventually "mp$n's gauges fill with water and lava" 4 5 "^drawn$" mpa_both_gauges mp7-filled; done
mpa_fill empty 0 empty 0
for n in 1 2; do as $n; eventually "mp$n's gauges empty again" 4 5 "^0 0$" mpa_gauges mp7-drained; done

section "MP-7: a reaction finishes in both open menus"
as 1
mpa_fill empty 0 water 8000
cmd "item replace block 365 100 3 container.0 with ae2:printed_logic_processor 4"
cmd "item replace block 365 100 3 container.1 with ae2:printed_silicon 4"
cmd "item replace block 365 100 3 container.2 with minecraft:redstone 4"
for n in 1 2; do as $n; eventually "mp$n sees the 4 logic processors" 20 10 "^ae2:logic_processor\*4$" mp_slot 100009; done
as 2; c click-slot 100009 shift >/dev/null; w 10
same "mp2 takes them" "$(mp_have ae2:logic_processor)" 4
as 1
eventually "mp1's output slot empties" 4 5 "^empty$" mp_slot 100009
same "mp1 got none" "$(mp_have ae2:logic_processor)" 0
for n in 1 2; do as $n; mp_close; cmd "clear @s"; done

section "MP-7: mp1 completes a Quantum Computer and mp2 sees it formed"
mpa_cpus(){ ae2say ae2debug cpus 381 100 1; }
mpa_formed(){ mp_block 381 101 4 | grep -o 'structure=[a-z]*'; }
mpa_chest(){ mp_data 379 100 1 Items; }
mpa_ncpus(){ mpa_cpus | grep -c '^cpu '; }
as 1
pad 376 -4 390 14 100
goto 386 101 10
me_network 380 100 0
mp_bus_cell 381 100 2 4=ae2:terminal
cmd "setblock 380 100 1 ae2:pattern_provider"
cmd "setblock 379 100 1 minecraft:chest"
cmd "fill 380 100 3 382 102 5 advanced_ae:quantum_structure"
cmd "setblock 381 101 4 advanced_ae:quantum_core"
cmd "setblock 381 101 5 minecraft:air"
w 30
put_pattern "380 100 1" 0 "1*minecraft:oak_log" "1*minecraft:diamond"
me_insert minecraft:oak_log 1 || no "MP-7: a log went into storage" "$(me_iface_items)"
mp_clear_hotbar
cmd "item replace entity @s hotbar.0 with advanced_ae:quantum_structure"; w 3; c select 1 >/dev/null
goto 381.5 100 7.5
c place 381 101 5 >/dev/null; w 20
eventually "mp1's last block forms one CPU of 27 blocks" 10 10 "bytes=268435456 co=8 blocks=27 busy=0" mpa_cpus
as 2
goto 386 100 10
eventually "mp2's client draws the computer formed" 10 10 "^structure=true$" mpa_formed
mp_use 384.5 100 4.5 382 101 4
same "mp2 opens the computer's screen" "$(mp_title)" "Quantum Computer Structural Glass"
w 20
shot mp7-qc-idle

section "MP-7: mp1 orders a craft and mp2's screen shows it"
as 1
cmd "clear @s"
mp_part_open 381 100 2 west
mp_term_click 0
same "mp1 gets the amount screen" "$(mp_title)" "Select Amount"
mp_craft_next
check "mp1's plan is ready" "$(mp_title)" "Crafting Plan"
mp_craft_start
eventually "the computer pushes the log into the chest" 20 10 "minecraft:oak_log" mpa_chest
check "the job runs on the Quantum Computer" "$(mpa_cpus)" "blocks=27 busy=1"
mp_close
as 2
w 20
shot mp7-qc-busy
mp_over "mp2's open screen shows the job" "$(mp_diff "$(mp_png mp7-qc-idle)" "$(mp_png mp7-qc-busy)" 140 40 394 230)" 100
c click-at 336 227 >/dev/null; w 20
eventually "mp2's Cancel button ends mp1's job" 20 10 "blocks=27 busy=0" mpa_cpus
same "the screen stays open" "$(mp_kind)" container

section "MP-7: mp1 breaks a block and the computer unforms for both"
as 1
mp_part_open 381 100 2 west
same "mp1 has a menu open on the same grid" "$(mp_kind)" container
mp_close
goto 381.5 100 7.5
c break 381 101 5 >/dev/null; w 20
eventually "the CPU is gone from the grid" 10 10 "^0$" mpa_ncpus
same "mp1's client draws it unformed" "$(mpa_formed)" "structure=false"
as 2
same "mp2's client draws it unformed" "$(mpa_formed)" "structure=false"
w 20
same "mp2's screen is still open" "$(mp_kind)" container
shot mp7-qc-broken
mp_over "mp2's open screen drops the CPU's size line for Not formed" "$(mp_diff "$(mp_png mp7-qc-idle)" "$(mp_png mp7-qc-broken)" 150 218 310 238)" 100
mp_close
cmd "kill @e[type=item]"
as 1
