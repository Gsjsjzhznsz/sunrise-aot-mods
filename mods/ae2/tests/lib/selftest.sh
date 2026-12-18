# shellcheck shell=bash
# The kit's own suite: the ME fixture comes up powered, stores and counts items, keeps them across a restart.

section "kit: the ME network fixture"
pad -4 -4 12 12 100
c tp 4 101 8 >/dev/null; w 20
me_network 0 100 0
# shellcheck disable=SC2086
me_online "the controller is online" $ME_CONTROLLER
# shellcheck disable=SC2086
me_online "the drive is online" $ME_DRIVE
read -r px py pz <<< "$ME_PORT"
me_online "the cable at the port is on the network" "$px" "$py" "$((pz - 1))"
same "the drive holds its cell" "$(say "data get block $ME_DRIVE Items" | grep -o 'item_storage_cell_64k' | head -1)" item_storage_cell_64k

section "kit: storing and counting"
same "an empty network counts no diamonds" "$(me_count minecraft:diamond)" 0
if me_insert minecraft:diamond 10; then ok "10 diamonds went in through the interface"; else no "10 diamonds went in through the interface" "$(me_iface_items)"; fi
if me_insert minecraft:emerald 5; then ok "5 emeralds went in"; else no "5 emeralds went in" "$(me_iface_items)"; fi
same "the network counts 10 diamonds" "$(me_count minecraft:diamond)" 10
same "and 5 emeralds" "$(me_count minecraft:emerald)" 5
same "counting gave them back: still 10 diamonds" "$(me_count minecraft:diamond)" 10
face 2 100 0 4; shot fixture

section "kit: unpowered"
cmd "setblock $ME_ENERGY minecraft:air"
# shellcheck disable=SC2086
me_offline "without the energy cell the drive goes offline" $ME_DRIVE
cmd "setblock $ME_ENERGY ae2:creative_energy_cell"
# shellcheck disable=SC2086
me_online "with it back the drive is online again" $ME_DRIVE

section "kit: across a restart"
kit_relaunch
c tp 4 101 8 >/dev/null; w 40
# shellcheck disable=SC2086
me_online "after the restart the drive is online" $ME_DRIVE
same "after the restart the network still counts 10 diamonds" "$(me_count minecraft:diamond)" 10
