# shellcheck shell=bash disable=SC2086
# MP-4: one player stocks through the requester block while another edits it from the requester terminal.

[ "$MP_CLIENTS" -ge 2 ] || { skip "MP-4 needs two clients"; return 0; }

mr_slot(){ mp_requester_slot 225 100 3; }
# The requester block screen is 195x212; row 0 is 19 px high from y 19.
mr_open_block(){ mp_use 225.5 100 5.5 225 100 3; mp_centred 195 212; MR_X=$OX; MR_Y=$OY; }
# The terminal screen is 195x231; with one requester listed, row 1 is its first slot.
mr_open_term(){ mp_part_open 225 100 2 west; mp_centred 195 231; MT_X=$OX; MT_Y=$OY; }
mr_stored(){ mp_stored "minecraft:$1|0|0|" $ME_DRIVE; }
# Back to mp1, whose requester screen has its own origin (mp2's terminal is another size).
mr_mp1(){ as 1; OX=$MR_X; OY=$MR_Y; }
mr_mp2(){ as 2; OX=$MT_X; OY=$MT_Y; }
mr_toggle_frame(){ mr_mp1; mp_click 60 8; shot "$1"; }
# PNG_A PNG_B: pixels that differ inside row 0's toggle.
mr_toggle_diff(){ mp_diff "$1" "$2" $((MR_X + 10)) $((MR_Y + 22)) $((MR_X + 22)) $((MR_Y + 34)); }

section "MP-4: fixture, a named requester, a crafting CPU and the terminal"
as 1
cmd "gamemode creative"
pad 220 -4 236 12 100
goto 230 101 8
me_network 224 100 0
cmd "setblock 224 100 1 ae2:4k_crafting_storage"
cmd "setblock 226 100 1 ae2:pattern_provider"
cmd "setblock 227 100 1 ae2:molecular_assembler"
mp_bus_cell 225 100 2 4=merequester:requester_terminal
cmd 'setblock 225 100 3 merequester:requester[facing=south]{components:{"minecraft:custom_name":"Beta Stock"}}'
w 30
cmd 'item replace block 226 100 1 container.0 with ae2:crafting_pattern[minecraft:custom_data={"ae2:pattern":{in:["1*minecraft:oak_log|0|0|"],out:["4*minecraft:oak_planks|0|0|"]}}] 1'
me_online "MP-4: the requester is online" 225 100 3
me_online "MP-4: the requester terminal is online" 225 100 2 4
me_insert minecraft:oak_log 16 || no "MP-4: oak logs went into storage" "$(me_iface_items)"
for n in 1 2; do as $n; cmd "gamemode creative"; cmd "clear @s"; done

section "MP-4: mp1 sets a stock level and the server keeps it"
as 1; mr_open_block
same "mp1 has the requester open" "$(mp_kind)" container
mp_requester_set minecraft:oak_planks 8 4
eventually "the requester's slot 0 asks for oak planks" 6 5 "minecraft:oak_planks|0|0|" mr_slot
check "with amount 8 and batch 4" "$(mr_slot)" "amount: 8L.*batch: 4L\|batch: 4L.*amount: 8L"
eventually "the dedicated server crafts up to the 8 planks" 15 20 "^8$" mr_stored oak_planks
same "mp1's requester screen is still open" "$(mp_kind)" container
w 60
mr_toggle_frame mp4-enabled

section "MP-4: mp2 edits from the terminal and mp1's open screen follows"
as 2; mr_open_term
same "mp2 has the requester terminal open" "$(mp_title)" "ME Requ. Terminal"
c type beta >/dev/null; w 10
mp_click 60 8
shot mp4-terminal
mp_click 16 47
eventually "mp2 switches the slot off" 6 5 "state: 0b" mr_slot
w 20
mr_toggle_frame mp4-disabled
mp_over "mp1's open screen redraws the toggle as off" "$(mr_toggle_diff "$(mp_png mp4-enabled)" "$(mp_png mp4-disabled)")" 20
mr_mp2; mp_click 16 47
eventually "mp2 switches it on again" 6 5 "state: 1b" mr_slot
w 20
mr_toggle_frame mp4-reenabled
same "mp1's toggle looks as it did before" "$(mr_toggle_diff "$(mp_png mp4-enabled)" "$(mp_png mp4-reenabled)")" 0

section "MP-4: mp1's amount edit with the terminal open, then mp2 leaves reach"
mr_mp1
mp_click 67 28 right; c type 12 >/dev/null; w 2; c key enter tap >/dev/null; w 5
eventually "mp1 raises the amount to 12" 6 5 "amount: 12L" mr_slot
eventually "the server crafts the higher level" 15 20 "^12$" mr_stored oak_planks
as 2; mr_open_term
same "mp2 has the terminal open again" "$(mp_title)" "ME Requ. Terminal"
goto 215.5 100 10.5
eventually "mp2's terminal closes out of reach" 6 5 "^playing$" mp_kind
as 1
same "mp1's requester screen stays open" "$(mp_kind)" container
mp_close
same "no log is lost or spent twice: 3 crafts used 3 of the 16" "$(mr_stored oak_log)" 13
