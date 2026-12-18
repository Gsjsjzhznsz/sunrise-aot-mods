# shellcheck shell=bash disable=SC2086
# MP-9: disconnecting with menus open, rejoining in the same client program, and restarting the whole server.

[ "$MP_CLIENTS" -ge 2 ] || { skip "MP-9 needs two clients"; return 0; }

mp9_slot(){ mp_requester_slot 545 100 3; }
mp9_open_requester(){ mp_use 545.5 100 5.5 545 100 3; mp_centred 195 212; }
# The caner is 176x170 with its tank icon at 46 37.
mp9_open_caner(){ mp_use 548.5 100 5.5 548 100 3; mp_centred 176 170; }
mp9_caner_water(){ shot "$1" >/dev/null; mp_fluid_px "$(mp_png "$1")" water $((OX + 46)) $((OY + 37)) $((OX + 62)) $((OY + 53)); }
mp9_open_iface(){ mp_use 551.5 100 5.5 551 100 3; }
# Which of the extended interface's two pages is laid out: the other page's slots sit off screen.
mp9_page(){ c ui | python3 -c '
import json, sys
x = {w["id"]: w["bounds"][0] for w in json.load(sys.stdin)["widgets"]}
first, second = (x.get("slot-%d" % n, -1) > 0 for n in (100000, 100018))
print("first" if first and not second else "second" if second and not first else "first=%s second=%s" % (first, second))'; }
mp9_max_health(){ reply "attribute @s minecraft:max_health get" | sed 's/.* is //'; }
mp9_armor(){ echo "magnet=$(mp_card head MAGNET) hp=$(mp_card chest HP_BUFFER) health=$(mp9_max_health)"; }
mp9_cpu(){ ae2say ae2debug cpus 545 100 1 | grep -o 'busy=[01]'; }

section "MP-9: fixture"
as 1
cmd "gamemode creative"
pad 540 -4 556 12 100
goto 550 101 9
me_network 544 100 0
cmd "setblock 545 100 3 merequester:requester[facing=south]"
cmd "setblock 548 100 3 extendedae:caner"
cmd 'data merge block 548 100 3 {stuff:[{key:"~minecraft:water|0|0|",amount:16000L}]}'
cmd "setblock 551 100 3 extendedae:ex_interface"
cmd "setblock 544 100 1 ae2:1k_crafting_storage"
cmd "setblock 546 100 1 ae2:pattern_provider"
cmd "setblock 547 100 1 minecraft:chest"
w 30
me_online "MP-9: the requester is online" 545 100 3
put_pattern "546 100 1" 0 "1*minecraft:oak_log" "1*minecraft:diamond"
put_pattern "546 100 1" 1 "1*minecraft:diamond 4*minecraft:cobblestone" "1*minecraft:emerald"
for n in 1 2; do as $n; cmd "gamemode creative"; cmd "clear @s"; goto "$((550 + 3 * n))" 100 9; done
as 1
mp_wear head 1.0E8 "$(mp_card_nbt MAGNET 4)"
mp_wear chest 1.0E8 "$(mp_card_nbt HP_BUFFER 20)"
w 10
ARMOR=$(mp9_armor)
check "mp1 wears its two cards" "$ARMOR" "^magnet=1 hp=1 "
mp9_open_requester
mp_requester_set minecraft:iron_ingot 64 1
eventually "mp1 set a request" 6 5 "amount: 64L" mp9_slot
mp_click 60 8; shot mp9-requester-on
MR_X=$OX; MR_Y=$OY

section "MP-9: mp1 disconnects with the requester open, mp2 keeps working"
mp_leave 1
as 2
mp9_open_requester
same "mp2 opens the same requester" "$(mp_kind)" container
mp_click 16 28
eventually "mp2 switches the request off" 6 5 "state: 0b" mp9_slot
mp_close
goto 554 100 9
mp_join 1
check "mp1 is back" "$(reply list)" "mp1"
mp9_open_requester
same "mp1 opens the requester again" "$(mp_kind)" container
mp_click 60 8; shot mp9-requester-off
mp_over "mp1's first screen after the rejoin shows mp2's change" "$(mp_diff "$(mp_png mp9-requester-on)" "$(mp_png mp9-requester-off)" $((MR_X + 10)) $((MR_Y + 22)) $((MR_X + 22)) $((MR_Y + 34)))" 20
mp_click 16 28
eventually "and mp1 can switch it on again" 6 5 "state: 1b" mp9_slot
mp_close

section "MP-9: a caner's tank is sent again after a mid-menu disconnect"
# A new login numbers its windows from the start, so a first menu repeats the window id of the last session's first.
mp_leave 1; mp_join 1
mp9_open_caner
check "mp1's first menu of this login is the caner" "$(mp_title)" "ME Caner"
mp_over "its tank draws water" "$(mp9_caner_water mp9-caner-before)" 100
mp_leave 1; mp_join 1
mp9_open_caner
check "after the rejoin mp1 opens the caner first again" "$(mp_title)" "ME Caner"
mp_over "after the rejoin the same first menu draws the water again" "$(mp9_caner_water mp9-caner-after)" 100
mp_close

section "MP-9: a paged screen starts on its first page after a rejoin"
mp9_open_iface
same "the extended interface opens on its first page" "$(mp9_page)" first
mp_origin 100000 8 71
mp_click -10 36
same "mp1 turns to the second page" "$(mp9_page)" second
mp_leave 1; mp_join 1
mp9_open_iface
same "after the rejoin it is on the first page again" "$(mp9_page)" first
mp_origin 100000 8 71
cmd "item replace entity @s hotbar.8 with minecraft:gold_ingot 1"; w 3
c click-slot 8 >/dev/null; w 2; mp_click 16 61; c click-slot 8 >/dev/null; w 5
cmd "item replace entity @s hotbar.8 with minecraft:air"
eventually "mp1 configures its first slot" 6 5 "minecraft:gold_ingot" mp_data 551 100 3
mp_close

section "MP-9: the armor config screen and a hotkey across a rejoin"
mp_open_config
mp_leave 1; mp_join 1
same "the cards and their effect come back" "$(mp9_armor)" "$ARMOR"
c key g tap >/dev/null
eventually "mp1 switches its magnet off" 4 5 "^0$" mp_card head MAGNET
mp_leave 1; mp_join 1
w 40
same "the switch stays off, with no key press replayed" "$(mp_card head MAGNET)" 0
mp_open_config
mp_close
ARMOR=$(mp9_armor)

section "MP-9: the whole server restarts just after a craft starts"
me_insert minecraft:oak_log 1 || no "MP-9: a log went into storage" "$(me_iface_items)"
me_insert minecraft:cobblestone 4 || no "MP-9: cobblestone went into storage" "$(me_iface_items)"
plan_begin 545 100 1 minecraft:emerald 1 >/dev/null
check "a two-step plan for an emerald is ready" "$(plan_wait 545 100 1 400)" "simulation=0"
REQUEST=$(mp9_slot)
AE=$(mp_armor_ae chest)
# Frozen, the crafting blocks do not tick: only the save itself can write what the CPU now holds.
cmd "tick freeze"
check "the job starts" "$(ae2say ae2debug plan 545 100 1 start)" "^started "
check "the CPU is busy before the restart" "$(mp9_cpu)" "busy=1"
mp_server_restart
cmd "tick unfreeze"
goto 550 101 9
me_online "after the restart the network is online" $ME_CONTROLLER
eventually "the CPU still holds its job" 10 10 "busy=1" mp9_cpu
same "the cobblestone is not back in storage: only the CPU can still have it" "$(mp_stored 'minecraft:cobblestone|0|0|' $ME_DRIVE)" 0
same "the request is as it was" "$(mp9_slot)" "$REQUEST"
check "the interface keeps its config" "$(mp_data 551 100 3)" "minecraft:gold_ingot"
same "mp1's cards, switches and effect are as they were" "$(mp9_armor)" "$ARMOR"
same "and its chestplate's AE" "$(mp_armor_ae chest)" "$AE"
mp9_open_caner
check "mp1 opens the caner on the new server" "$(mp_title)" "ME Caner"
mp_over "mp1 sees the caner's water" "$(mp9_caner_water mp9-caner-restart)" 100
mp_close
as 2
mp9_open_requester
same "mp2 opens the requester on the new server" "$(mp_kind)" container
mp_close
goto 554 100 9
as 1
cmd "item replace block 546 100 1 container.9 with minecraft:diamond 1"
eventually "the second step gets the cobblestone the CPU held across the restart" 20 10 "minecraft:cobblestone" mp_data 547 100 1 Items
cmd "item replace block 546 100 1 container.9 with minecraft:emerald 1"
eventually "returning the emerald ends the job from before the restart" 20 10 "busy=0" mp9_cpu
same "the emerald is in storage" "$(me_count minecraft:emerald)" 1
cmd "clear @s"
