# shellcheck shell=bash disable=SC2086
# MP-1: two players on one network at once, each with its own terminal, cursor and view of one interface.

[ "$MP_CLIENTS" -ge 2 ] || { skip "MP-1 needs two clients"; return 0; }

section "MP-1: fixture, one network with two terminals"
as 1
cmd "gamemode creative"
pad 100 -4 116 12 100
goto 110 101 8
me_network 104 100 0
mp_bus_cell 105 100 1 4=ae2:terminal
mp_bus_cell 105 100 2 5=ae2:terminal
w 20
me_online "MP-1: the drive is online" $ME_DRIVE
me_online "MP-1: mp1's terminal is online" 105 100 1 4
me_online "MP-1: mp2's terminal is online" 105 100 2 5
me_insert minecraft:diamond 10 || no "MP-1: diamonds went into storage" "$(me_iface_items)"
me_insert minecraft:iron_ingot 40 || no "MP-1: iron went into storage" "$(me_iface_items)"
for n in 1 2; do as $n; cmd "gamemode creative"; cmd "clear @s"; done

section "MP-1: both terminals open at once, each player takes its own stack"
as 1; mp_part_open 105 100 1 west
as 2; mp_part_open 105 100 2 east
same "mp2's terminal is open" "$(mp_kind)" container
mp_term_click 1
same "mp2 takes the iron" "$(mp_carried)" "minecraft:iron_ingot*40"
as 1
same "mp1's terminal is still open" "$(mp_kind)" container
same "mp1's cursor is empty after mp2's click" "$(mp_carried)" none
mp_term_click 0
same "mp1 takes the diamonds" "$(mp_carried)" "minecraft:diamond*10"
as 2
same "mp2's cursor still holds only the iron" "$(mp_carried)" "minecraft:iron_ingot*40"
same "mp2 got no diamond" "$(mp_have minecraft:diamond)" 0
mp_term_click 0
same "mp2 puts the iron back" "$(mp_carried)" none
as 1
same "mp1 got no iron" "$(mp_have minecraft:iron_ingot)" 0
mp_term_click 2
same "mp1 puts the diamonds back" "$(mp_carried)" none

section "MP-1: an insert by one player reaches the other's open terminal"
cmd "item replace entity @s hotbar.0 with minecraft:emerald 7"; w 5
c click-slot 0 shift >/dev/null; w 20
same "mp1's emeralds left its hotbar" "$(mp_have minecraft:emerald)" 0
as 2
w 10
shot mp1-terminal-live-update
mp_term_click 1
same "mp2 takes the emeralds from the cell they appeared in" "$(mp_carried)" "minecraft:emerald*7"
mp_term_click 1
same "and puts them back" "$(mp_carried)" none
mp_close
goto 112 100 8
as 1; mp_close
same "the network holds 10 diamonds" "$(me_count minecraft:diamond)" 10
same "the network holds 40 iron" "$(me_count minecraft:iron_ingot)" 40
same "the network holds 7 emeralds" "$(me_count minecraft:emerald)" 7

section "MP-1: both players on one interface"
as 1; mp_use 107.5 100 2.5 $ME_IFACE
as 2; mp_use 109.5 100 0.5 $ME_IFACE
check "mp2 has the interface open" "$(mp_title)" "ME Interface"
same "its first stock slot is empty" "$(mp_slot 100000)" empty
as 1
check "mp1 has the same interface open" "$(mp_title)" "ME Interface"
read -r X Y <<< "$(me_config_xy 0)"
cmd "item replace entity @s hotbar.8 with minecraft:iron_ingot 16"; w 3
c click-slot 8 >/dev/null; w 2; c click-at "$X" "$Y" >/dev/null; w 3; c click-slot 8 >/dev/null; w 3
as 2
eventually "mp2's open menu shows the iron mp1 configured" 4 5 "^minecraft:iron_ingot\*16$" mp_slot 100000
shot mp1-interface-shared
as 1
c click-at "$X" "$Y" >/dev/null; w 3
cmd "item replace entity @s hotbar.8 with minecraft:air"
as 2
eventually "and empties again when mp1 clears the config" 6 10 "^empty$" mp_slot 100000
mp_close
same "mp1's menu stays open after mp2 closes" "$(as 1; mp_kind)" container
as 1; mp_close
