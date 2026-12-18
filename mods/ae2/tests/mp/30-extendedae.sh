# shellcheck shell=bash disable=SC2086
# MP-5: ExtendedAE's provider, access terminal, wireless connectors, wireless terminal and assembler matrix with two players.

[ "$MP_CLIENTS" -ge 2 ] || { skip "MP-5 needs two clients"; return 0; }

mpe_pattern(){ echo "$1[minecraft:custom_data={\"ae2:pattern\":{in:[$2],out:[$3]}}]"; }
mpe_use_air(){ c look 0 -80 >/dev/null; w 2; c use-item >/dev/null; w 15; }
# Sets OX OY to the extended access terminal's top-left (209 wide, 148 + 18 rows high).
mpe_access_origin(){ read -r OX OY <<< "$(c ui | python3 -c '
import json, sys
d = json.load(sys.stdin)
w9 = next(w for w in d["widgets"] if w["id"] == "slot-9")
x, y = w9["bounds"][:2]
for rows in range(2, 40):
    top = int((d["gui_size"][1] - 148 - 18 * rows) / 2)
    if int(top + 66 + 18 * rows) == int(y):
        print(int(x - 22), top)
        break')"; }

section "MP-5: fixture, network A and the controller-less network B"
as 1
cmd "gamemode creative"
pad 256 -4 304 14 100
goto 270 101 8
me_network 264 100 0
cmd "setblock 283 100 0 ae2:creative_energy_cell"
cmd "setblock 284 100 0 ae2:drive"
cmd 'item replace block 284 100 0 container.0 with ae2:item_storage_cell_64k[custom_data={"ae2:cell":{a:[L;64L],k:["minecraft:diamond|0|0|"]}}]'
cmd "setblock $ME_PORT extendedae:ex_pattern_provider"
mp_bus_cell 265 100 2 1=extendedae:ex_pattern_access_part
cmd "setblock 264 100 1 extendedae:wireless_connect"
cmd "setblock 284 100 1 extendedae:wireless_connect"
cmd "setblock 266 100 2 ae2:wireless_access_point[facing=east]"
w 30
me_online "MP-5: the extended pattern provider is online" $ME_PORT
me_online "MP-5: the access terminal is online" 265 100 2 1
me_online "MP-5: the access point is online" 266 100 2
for n in 1 2; do as $n; cmd "gamemode creative"; cmd "clear @s"; done

section "MP-5: both players on one extended pattern provider"
as 1; mp_use 265.5 100 5.5 $ME_PORT
as 2; mp_use 267.5 100 3.5 $ME_PORT
check "mp2 has the extended provider open" "$(mp_title)" "Extended Pattern Provider"
same "its first pattern slot is empty" "$(mp_slot 100000)" empty
as 1
cmd "item replace entity @s hotbar.0 with $(mpe_pattern ae2:processing_pattern '"1*minecraft:oak_log|0|0|"' '"4*minecraft:oak_planks|0|0|"')"; w 5
c click-slot 0 >/dev/null; w 3; c click-slot 100000 >/dev/null; w 5
as 2
eventually "mp2's open menu shows the pattern mp1 inserted" 4 5 "^ae2:processing_pattern\*1$" mp_slot 100000
c click-slot 100000 >/dev/null; w 5
same "mp2 takes it" "$(mp_carried)" "ae2:processing_pattern*1"
as 1
eventually "mp1's menu shows the slot empty" 4 5 "^empty$" mp_slot 100000
as 2
c click-slot 100000 >/dev/null; w 5
as 1
eventually "mp2 puts it back and mp1 sees it again" 4 5 "^ae2:processing_pattern\*1$" mp_slot 100000
for n in 1 2; do as $n; mp_close; done

section "MP-5: the access terminal's highlight is shown to the player who asked"
as 1; goto 270 100 8
as 2
goto 265.5 101 2.5; c look-at 265.5 100.97 2.5 >/dev/null; w 3; c interact 265 100 2 >/dev/null; w 20
same "mp2 has the extended access terminal open" "$(mp_kind)" container
mpe_access_origin
shot mp5-access-terminal
mp_click 12 78
eventually "mp2 is told where the provider is" 4 5 "highlighted at: \[265, 100, 3\]" mp_bar
as 1
nocheck "mp1 is told nothing" "$(mp_bar)" "highlighted"
as 2; mp_close

section "MP-5: mp1 links the wireless connectors, mp2 sees one grid"
as 1
mp_clear_hotbar
cmd "item replace entity @s hotbar.0 with extendedae:wireless_tool"; w 3; c select 1 >/dev/null
mp_use 264.5 100 3.5 264 100 1
check "the wireless tool binds the first connector" "$(mp_bar)" "Bound to X: 264, Y: 100, Z: 1"
mp_use 284.5 100 3.5 284 100 1
check "and connects the second" "$(mp_bar)" "Connected to X: 264, Y: 100, Z: 1"
as 2
goto 270 100 8
eventually "mp2's client draws the connector as connected" 10 10 "connected=true" mp_block 264 100 1
mp_use 262.5 100 1.5 264 100 1
check "mp2 opens the connector's screen" "$(mp_title)" "Wireless Connector"
shot mp5-connector
mp_close
same "mp2 reads network B's 64 diamonds through network A" "$(me_count minecraft:diamond)" 64
goto 270 100 10

section "MP-5: mp1 uses a wireless extended terminal in range and walks out of it"
as 1
mp_clear_hotbar
cmd "item replace entity @s hotbar.0 with extendedae:wireless_ex_ct"; w 3
c select 9 >/dev/null; mp_use 266.5 100 4.5 266 100 2
mp_origin 9 8 84
c click-slot 0 >/dev/null; w 3; mp_click 201 18; w 10; mp_click 201 76; c click-slot 0 >/dev/null; w 5
mp_close
check "the access point links mp1's terminal" "$(reply 'data get entity @s Inventory[{Slot:0b}].components')" '"ae2:link": \[I; 266, 100, 2\]'
goto 275.5 100 9.5
c select 1 >/dev/null; w 3; mpe_use_air
same "mp1 opens the terminal away from the access point" "$(mp_title)" "Wireless Extended Crafting Terminal"
cmd "item replace entity @s hotbar.1 with minecraft:emerald 5"; w 5
c click-slot 1 shift >/dev/null; w 20
same "the emeralds leave mp1's hotbar" "$(mp_have minecraft:emerald)" 0
shot mp5-wireless-terminal
same "mp2 finds them in the network" "$(as 2; me_count minecraft:emerald)" 5
as 2; goto 270 100 10
as 1
same "mp1's wireless terminal is still open" "$(mp_kind)" container
goto 302.5 100 9.5
eventually "out of range the terminal closes" 10 5 "^playing$" mp_kind
cmd "clear @s"

section "MP-5: fixture, an assembler matrix on its own network"
mpe_cpu_idle(){ ae2say ae2debug cpus 313 100 1 | grep -o 'busy=[01]'; }
# Sets MX MY from the open 195x199 matrix screen.
mpe_matrix_open(){ mp_use "$1" 100 4.5 "$2" 101 4; mp_origin 9 8 117; MX=$OX; MY=$OY; }
# NAME: a hash of the "Running Jobs" line of the current player's open matrix screen.
mpe_jobs(){
  shot "$1" >/dev/null
  python3 -c '
import hashlib, sys
from PIL import Image
path, gw, x, y = sys.argv[1], float(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4])
im = Image.open(path).convert("RGB")
k = im.width / gw
print(hashlib.md5(im.crop((int((x + 80) * k), int((y + 19) * k), int((x + 168) * k), int((y + 28) * k))).tobytes()).hexdigest()[:10])' \
    "$(mp_png "$1")" "$(mp_gui_width)" "$MX" "$MY"
}
pad 308 -4 330 14 100
goto 320 101 10
me_network 312 100 0
cmd "setblock 312 100 1 ae2:4k_crafting_storage"
cmd "setblock $ME_PORT ae2:fluix_glass_cable"
while read -r line; do cmd "$line"; done < <(python3 - <<'PY'
size = (3, 3, 4)
frames, walls, inner = [], [], []
for y in range(size[1]):
    for z in range(size[2]):
        for x in range(size[0]):
            edges = sum((x, y, z)[a] in (0, size[a] - 1) for a in range(3))
            at = "setblock %d %d %d extendedae:assembler_matrix_" % (314 + x, 100 + y, 3 + z)
            if edges >= 2:
                frames.append(at + "frame")
            elif edges == 1:
                walls.append(at + ("glass" if x == 0 else "wall"))
            else:
                inner.append(at + ("crafter" if inner else "pattern"))
print("\n".join(frames + walls + inner))
PY
)
w 40
me_online "MP-5: the matrix is formed and online" 314 100 3
me_insert minecraft:oak_planks 64 || no "MP-5: planks went into storage" "$(me_iface_items)"
for n in 1 2; do as $n; cmd "gamemode creative"; cmd "clear @s"; done

section "MP-5: mp1 loads a pattern, both watch the matrix craft"
as 1
cmd "item replace entity @s hotbar.0 with $(mpe_pattern ae2:crafting_pattern '"1*minecraft:oak_planks|0|0|","1*minecraft:oak_planks|0|0|"' '"4*minecraft:stick|0|0|"')"; w 3
as 2; mpe_matrix_open 318.5 316
same "mp2 has the matrix open" "$(mp_kind)" container
as 1; mpe_matrix_open 311.5 314
c click-slot 0 >/dev/null; w 3; c click-at $((MX + 16)) $((MY + 39)) >/dev/null; w 10
check "the pattern core holds mp1's pattern" "$(mp_data 315 101 4)" '4\*minecraft:stick'
as 2
c click-at $((MX + 150)) $((MY + 7)) >/dev/null; w 10
shot mp5-matrix-pattern
mp_over "mp2's open matrix screen draws the new pattern" "$(mp_ink "$(mp_png mp5-matrix-pattern)" $((MX + 8)) $((MY + 31)))" 40
IDLE2=$(mpe_jobs mp5-jobs-idle)
as 1; c click-at $((MX + 150)) $((MY + 7)) >/dev/null; w 3
IDLE1=$(mpe_jobs mp5-jobs-idle)
same "both see the same idle job count" "$IDLE1" "$IDLE2"
plan_begin 313 100 1 minecraft:stick 128 >/dev/null
check "the plan for 128 sticks is complete" "$(plan_wait 313 100 1 200)" "simulation=0"
cmd "tick rate 2"
check "the job starts" "$(ae2say ae2debug plan 313 100 1 start)" "^started "
w 6
RUN1=$(mpe_jobs mp5-jobs-running)
as 2; RUN2=$(mpe_jobs mp5-jobs-running)
cmd "tick rate 20"
same "mp1 and mp2 see the same running job count" "$RUN1" "$RUN2"
same "which is not the idle one" "$([ "$RUN2" != "$IDLE2" ] && echo changed || echo same)" changed
as 1
eventually "the job finishes" 20 10 "busy=0" mpe_cpu_idle
w 20
same "mp1's count is back to idle" "$(mpe_jobs mp5-jobs-done)" "$IDLE1"
mp_close
as 2
same "mp2's count is back to idle" "$(mpe_jobs mp5-jobs-done)" "$IDLE2"
mp_close
as 1
same "the network holds a full stack of the sticks" "$(me_count minecraft:stick)" 64
