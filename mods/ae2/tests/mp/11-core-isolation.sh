# shellcheck shell=bash disable=SC2086
# MP-2: a menu that closes for one player (reach, removed block) leaves the other player's menu working.

[ "$MP_CLIENTS" -ge 2 ] || { skip "MP-2 needs two clients"; return 0; }

section "MP-2: fixture"
as 1
cmd "gamemode creative"
pad 140 -8 156 24 100
goto 150 101 8
me_network 144 100 0
mp_bus_cell 145 100 2 5=ae2:terminal
w 20
me_online "MP-2: the drive is online" $ME_DRIVE
me_online "MP-2: the terminal is online" 145 100 2 5
for n in 1 2; do as $n; cmd "gamemode creative"; cmd "clear @s"; done

section "MP-2: mp2 leaves reach of the drive, mp1's terminal stays"
as 1; mp_part_open 145 100 2 east
as 2; mp_use 146.5 100 -2.5 $ME_DRIVE
check "mp2 has the drive open" "$(mp_title)" "Drive"
goto 146.5 100 20.5
eventually "mp2's drive menu closes out of reach" 6 5 "^playing$" mp_kind
as 1
same "mp1's terminal is still open" "$(mp_kind)" container
cmd "item replace entity @s hotbar.0 with minecraft:iron_ingot 12"; w 5
c click-slot 0 shift >/dev/null; w 20
same "mp1's terminal still accepts an insert" "$(mp_have minecraft:iron_ingot)" 0
mp_term_click 0
same "and gives the stack back" "$(mp_carried)" "minecraft:iron_ingot*12"
mp_term_click 0

section "MP-2: mp1 leaves reach of the terminal, mp2's drive stays"
as 2; mp_use 146.5 100 -2.5 $ME_DRIVE
check "mp2 has the drive open again" "$(mp_title)" "Drive"
as 1
goto 150.5 100 20.5
eventually "mp1's terminal closes out of reach" 6 5 "^playing$" mp_kind
as 2
same "mp2's drive menu is still open" "$(mp_kind)" container
same "mp2's drive still shows its cell" "$(mp_slot 100000)" "ae2:item_storage_cell_64k*1"

section "MP-2: the drive is removed while mp2 looks at it, mp1 opens the terminal again"
as 1
cmd "setblock $ME_DRIVE minecraft:air"
as 2
eventually "mp2's drive menu closes with the block" 6 5 "^playing$" mp_kind
cmd "kill @e[type=item]"
as 1; mp_part_open 145 100 2 east
same "mp1's terminal opens on the shrunken network" "$(mp_kind)" container
mp_close
