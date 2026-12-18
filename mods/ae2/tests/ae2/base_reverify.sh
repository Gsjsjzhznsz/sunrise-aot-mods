#!/bin/bash
# AE2 base behaviours re-verified in game after S1/S2/S4: crafting blocks off the barrel template, hz_* migration, matter
# cannon ammo from data packs, IO port, crank, energy level emitter, vibration chamber, sky stone chest, tiny TNT,
# /ae2 commands and the ME network fixture. tests/ingame.sh tests/ae2/base_reverify.sh
if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  exec "$(cd "$(dirname "$0")/../.." && pwd)/tests/ingame.sh" "$0"
fi
. "$KIT_ROOT/tests/ae2/lib.sh"

blockstate(){ c block "$@" | python3 -c 'import json, sys; print(json.load(sys.stdin)["state"])'; }
stone_count(){ c blocks "$@" | python3 -c 'import json, sys; print(json.load(sys.stdin).get("counts", {}).get("minecraft:stone", 0))'; }

section "base: ME network fixture and autocrafting basics"
pad 200 -4 260 40 100
c tp 208 101 8 >/dev/null; w 20
me_network 204 100 0
# shellcheck disable=SC2086
me_online "the controller is online" $ME_CONTROLLER
read -r PX PY PZ <<< "$ME_PORT"
me_insert minecraft:diamond 10 && ok "10 diamonds stored" || no "10 diamonds stored" "$(me_iface_items)"
same "the network counts them" "$(me_count minecraft:diamond)" 10

section "base: S2 crafting blocks (off the barrel template) join a network and form a CPU"
i=0
CRAFT=(1k_crafting_storage 4k_crafting_storage 16k_crafting_storage 64k_crafting_storage 256k_crafting_storage crafting_unit crafting_accelerator crafting_monitor)
for b in "${CRAFT[@]}"; do cmd "setblock $((PX + i)) $PY $PZ ae2:$b"; i=$((i + 1)); done
w 30
i=0
for b in "${CRAFT[@]}"; do
  st=$(blockstate $((PX + i)) "$PY" "$PZ")
  # The plain crafting unit never had a powered property (it is only formed or not).
  case "$b" in crafting_unit) want="^ae2:$b\[.*structure=true";; *) want="^ae2:$b\[.*powered=true.*structure=true";; esac
  check "ae2:$b is placed, formed$([ "$b" = crafting_unit ] || echo ' and powered')" "$st" "$want"
  i=$((i + 1))
done
check "the crafting monitor keeps its facing" "$(blockstate $((PX + 7)) "$PY" "$PZ")" "facing=north"
check "the storage block keeps its block entity" "$(ae2say data get block "$PX" "$PY" "$PZ")" 'ae2:1k_crafting_storage'
face "$PX" "$PY" "$PZ" 3
c interact "$PX" "$PY" "$PZ" >/dev/null; w 8
check "using a crafting block opens the CPU screen, not a beacon's" "$(c screen)" "1k Crafting Storage"
shot crafting-cpu-screen
c close >/dev/null; w 3
cmd "setblock $((PX + 8)) $PY $PZ ae2:pattern_provider"; w 5
put_pattern "$((PX + 8)) $PY $PZ" 0 "1*minecraft:birch_log" "4*minecraft:birch_planks"
me_insert minecraft:birch_log 4 || no "birch logs stored" "$(me_iface_items)"
small(){ plan_begin "$((PX + 8))" "$PY" "$PZ" minecraft:birch_planks 16 >/dev/null; plan_wait "$((PX + 8))" "$PY" "$PZ" 200; }
eventually "a plan for 16 planks is complete on the crafting blocks' network" 20 10 "ready amount=16 .*simulation=0" small
check "the job starts on a CPU made of the crafting blocks" "$(ae2say ae2debug plan "$((PX + 8))" "$PY" "$PZ" start)" "^started "

section "base: hz_* legacy blocks and plain cables are queued for migration (checked after the restart)"
cmd "setblock 230 100 0 ae2:hz_fcable_fluix_glass_cable"
cmd "setblock 232 100 0 ae2:hz_fcb0_0"
cmd "setblock 234 100 0 ae2:hz_fcl0_0"
cmd "setblock 236 100 0 ae2:fluix_glass_cable"
w 5
check "the legacy twin is placeable before the restart" "$(blockstate 230 100 0)" "^ae2:hz_fcable_fluix_glass_cable"

section "base: matter cannon ammo from data packs"
me_network 204 100 14 "ae2:matter_cannon[custom_data={internalCurrentPower:200000.0d}]"
CD="204 100 14"; CAN_DRIVE="206 100 14"
me_insert minecraft:copper_nugget 8 && ok "copper nuggets (the c:copper_nuggets tag) are cannon ammo" || no "copper nuggets are cannon ammo" "$(me_iface_items)"
check "the cannon cell holds them" "$(ae2say data get block $CAN_DRIVE)" "copper_nugget"
cmd "item replace entity @s hotbar.0 from block $CAN_DRIVE container.0"; w 3; c select 1 >/dev/null
# The wall is 20 stone blocks; the shot's ray picks whichever it meets first, so the count is what shows a break.
fire(){
  cmd "fill 215 100 18 215 103 22 minecraft:stone"; w 3
  c tp 220.5 101 20.5 >/dev/null; w 3; c look-at block 215 101 20 >/dev/null; w 3
  c use-item >/dev/null; w 10
  stone_count 215 100 18 215 103 22
}
same "a copper nugget (weight 63.5) breaks wall blocks (the shot leaves fewer than 20 of 20)" "$([ "$(fire)" -lt 20 ] && echo broke)" broke
DP=$GAME_DIR/saves/$WORLD/datapacks/ae2s0
mkdir -p "$DP/data/ae2/recipe/matter_cannon/nuggets"
echo '{"pack":{"pack_format":94,"min_format":94,"max_format":999,"description":"S0 cannon test"}}' > "$DP/pack.mcmeta"
echo '{"type":"ae2:matter_cannon","ammo":{"item":"minecraft:copper_nugget"},"weight":1.0}' > "$DP/data/ae2/recipe/matter_cannon/nuggets/copper.json"
ae2say 'datapack enable "file/ae2s0"' >/dev/null; w 60
# FINDING (src/tool_cells.rs, not fixed here): `datapack enable` alone leaves the old ammo table; only `/reload` applies it.
echo "  finding: after 'datapack enable' alone the wall has $(fire) of 20 stone blocks (20 means the pack applied)"
ae2say reload >/dev/null; w 80
same "a data pack overrides copper's weight to 1 (after /reload): the shot breaks nothing (20 of 20 left)" "$(fire)" 20
echo '{"fabric:load_conditions":[{"condition":"fabric:all_mods_loaded","values":["no_such_mod"]}],"type":"ae2:matter_cannon","ammo":{"item":"minecraft:copper_nugget"},"weight":1.0}' > "$DP/data/ae2/recipe/matter_cannon/nuggets/copper.json"
ae2say reload >/dev/null; w 80
me_network 204 100 28 "ae2:matter_cannon[custom_data={internalCurrentPower:200000.0d}]"
if me_insert minecraft:copper_nugget 4; then no "a data pack removes copper as ammo" "the empty cannon took copper nuggets"; else ok "a data pack removes copper as ammo (the empty cannon refuses it)"; fi
ae2say 'datapack disable "file/ae2s0"' >/dev/null; w 60

section "base: crank, energy level emitter, vibration chamber, sky stone chest, tiny TNT"
cmd "setblock 240 100 4 ae2:charger"; cmd "setblock 240 100 5 ae2:crank[facing=south]"; w 5
face 240 100 5 3
for _ in 1 2 3; do c interact 240 100 5 >/dev/null; w 22; done
check "three crank turns put 480 AE in the charger" "$(ae2say data get block 240 100 4)" "internalCurrentPower: 480.0d"
cmd "setblock 244 100 8 ae2:fluix_glass_cable"; cmd "setblock 244 100 9 ae2:creative_energy_cell"
cmd "setblock 245 100 8 ae2:energy_level_emitter[facing=east]"; cmd "setblock 246 100 8 minecraft:redstone_lamp"
w 30; check "the energy level emitter lights a lamp while the network has energy" "$(blockstate 246 100 8)" "lit=true"
cmd "setblock 244 100 9 minecraft:air"; w 60; check "and stops when the energy is gone" "$(blockstate 246 100 8)" "lit=false"
cmd "setblock 248 100 4 ae2:vibration_chamber"; cmd "item replace block 248 100 4 container.0 with minecraft:coal 4"; w 40
check "the vibration chamber burns coal" "$(ae2say data get block 248 100 4)" "burn_rate"
check "the vibration chamber is lit" "$(blockstate 248 100 4)" "powered=true"
cmd "setblock 252 100 4 ae2:sky_stone_chest"; face 252 100 4 3; c interact 252 100 4 >/dev/null; w 8
check "the sky stone chest opens" "$(c screen)" "Sky Stone Chest"
c close >/dev/null; w 3
cmd "fill 252 100 18 256 103 22 minecraft:stone"; w 3
before=$(stone_count 252 100 18 256 103 22)
cmd "setblock 254 101 20 ae2:tiny_tnt"; cmd "setblock 254 102 20 minecraft:redstone_block"; w 100
after=$(stone_count 252 100 18 256 103 22)
echo "  stone blocks in the cube: $before before, $after after"
if [ "$after" -lt "$before" ]; then ok "tiny TNT lit by redstone blows holes in the stone cube"; else no "tiny TNT lit by redstone blows holes" "$before -> $after"; fi

section "base: IO port empties a cell into the network"
me_network 204 100 34 ae2:item_storage_cell_1k
# shellcheck disable=SC2086
IO_DRIVE="$ME_DRIVE"; IO_FIX="$ME_PORT"
me_insert minecraft:diamond 10 || no "diamonds into the 1k cell" "$(me_iface_items)"
cmd "setblock $IO_FIX ae2:io_port"; w 10
# shellcheck disable=SC2086
cmd "item replace block $IO_FIX container.0 from block $IO_DRIVE container.0"
cmd "item replace block $IO_DRIVE container.0 with ae2:item_storage_cell_64k"
w 60
check "the emptied cell moved to the IO port's output" "$(ae2say data get block $IO_FIX)" "item_storage_cell_1k"
same "the network now counts the 10 diamonds from the cell" "$(me_count minecraft:diamond)" 10

section "base: /ae2 commands"
check "/ae2 list" "$(ae2say ae2 list)" "reloadconfig"
check "/ae2 chunklogger toggles on" "$(ae2say ae2 chunklogger)" "."
ae2say ae2 chunklogger >/dev/null
check "/ae2 channelmode reads the mode" "$(ae2say ae2 channelmode)" "default"
check "/ae2 channelmode x2 sets it" "$(ae2say ae2 channelmode x2)" "x2"
check "and writes it to common.json" "$(cat "$GAME_DIR/config/ae2/common.json")" '"channels": "x2"'
check "/ae2 channelmode back to default" "$(ae2say ae2 channelmode default)" "default"
check "/ae2 spatial with no plots" "$(ae2say ae2 spatial)" "."
check "/ae2 reloadconfig" "$(ae2say ae2 reloadconfig)" "reloaded"
check "/ae2 tickmonitor" "$(ae2say ae2 tickmonitor true)" "on"
ae2say ae2 tickmonitor false >/dev/null

section "base: after a restart the crafting blocks and the legacy blocks"
kit_relaunch
c tp 208 101 8 >/dev/null; w 60
i=0
for b in "${CRAFT[@]}"; do
  check "after the restart ae2:$b is still formed" "$(blockstate $((PX + i)) "$PY" "$PZ")" "^ae2:$b\[.*structure=true"
  i=$((i + 1))
done
eventually "ae2:hz_fcable_fluix_glass_cable became a cable bus" 20 10 "^ae2:cable_bus" blockstate 230 100 0
check "hz_fcable keeps its cable kind" "$(ae2say data get block 230 100 0)" "fluix_glass_cable"
eventually "an hz_fcb twin became a cable bus" 20 10 "^ae2:cable_bus" blockstate 232 100 0
eventually "an hz_fcl twin became a cable bus" 20 10 "^ae2:cable_bus" blockstate 234 100 0
eventually "a plain cable block became a cable bus" 20 10 "^ae2:cable_bus" blockstate 236 100 0
# shellcheck disable=SC2086
me_online "after the restart the network is online" $ME_CONTROLLER
