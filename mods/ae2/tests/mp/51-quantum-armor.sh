# shellcheck shell=bash disable=SC2086
# MP-8: two players in Quantum Armor: config screen, AE drain and hotkeys stay each player's own.

[ "$MP_CLIENTS" -ge 2 ] || { skip "MP-8 needs two clients"; return 0; }

mpq_server_ae(){ reply "data get entity @s equipment.$1.components.\"minecraft:custom_data\".internalCurrentPower" | python3 -c 'import re, sys; m = re.search(r"data: ([-0-9.E]+)d", sys.stdin.read()); print(float(m.group(1)) if m else -1)'; }

section "MP-8: fixture, a long floor and both players in survival"
as 1
pad 480 -4 580 12 100
for n in 1 2; do as $n; cmd "gamemode creative"; cmd "clear @s"; goto 488.5 100 "$((n * 3)).5"; cmd "gamemode survival"; done

section "MP-8: both config screens open, each installs on its own armor"
as 1
mp_wear legs 1.0E8
cmd "item replace entity @s hotbar.1 with advanced_ae:sprint_speed_card"; w 5
as 2
mp_wear chest 1.0E8
cmd "item replace entity @s hotbar.1 with advanced_ae:flight_card"; w 5
as 1; mp_open_config
as 2; mp_open_config
as 1
c click-slot 1 >/dev/null; w 3; c click-slot 300 >/dev/null; w 25
same "mp1's Sprint Speed card is installed in its leggings" "$(mp_card legs SPRINT_SPEED)" 1
as 2
c click-slot 1 >/dev/null; w 3; c click-slot 300 >/dev/null; w 25
same "mp2's Flight card is installed in its chestplate" "$(mp_card chest FLIGHT)" 1
same "mp2 wears no leggings, so nothing of mp1's" "$(mp_armor legs)" ""
shot mp8-config
as 1
same "mp1 wears no chestplate, so nothing of mp2's" "$(mp_armor chest)" ""
shot mp8-config
for n in 1 2; do as $n; mp_close; done

section "MP-8: sprinting drains AE on the server and the client shows the same value"
as 1
BEFORE=$(mpq_server_ae legs)
goto 520.5 100 3.5
# Four 2.5 s legs, east and back: long ones leave the floor at this speed.
for yaw in -90 90 -90 90; do c look $yaw 0 >/dev/null; w 3; c move forward 2.5 --sprint >/dev/null; done
w 40
same "mp1 is still on the floor" "$(c state | python3 -c 'import json, sys; print(json.load(sys.stdin)["player"]["position"][1])')" 100.0
SERVER=$(mpq_server_ae legs); CLIENT=$(mp_armor_ae legs)
echo "  leggings AE: before $BEFORE, after 200 ticks of sprinting server $SERVER client $CLIENT"
same "the server's AE went down" "$(python3 -c "print('yes' if 0 <= $SERVER < $BEFORE else 'no')")" yes
same "mp1's client holds the server's value" "$CLIENT" "$SERVER"

section "MP-8: the magnet hotkey toggles only the presser's helmet"
for n in 1 2; do as $n; goto 488.5 100 "$((n * 3)).5"; mp_wear head 1.0E8 "$(mp_card_nbt MAGNET 4)"; w 5; done
as 1; c key g tap >/dev/null
eventually "mp1 is told its Magnet Card switched off" 4 5 "Magnet" mp_bar
same "mp1's magnet is off" "$(mp_card head MAGNET)" 0
as 2
nocheck "mp2 is told nothing" "$(mp_bar)" "Magnet"
same "mp2's magnet is still on" "$(mp_card head MAGNET)" 1
c key g tap >/dev/null
eventually "mp2's own key press answers mp2" 4 5 "Magnet" mp_bar
same "mp2's magnet is off" "$(mp_card head MAGNET)" 0
as 1
same "mp1's magnet stayed as mp1 left it" "$(mp_card head MAGNET)" 0
c key g tap >/dev/null; w 10
same "mp1 switches it on again" "$(mp_card head MAGNET)" 1

skip "MP-8: mp2 seeing the 3D armor model (this build has no GeckoLib code, see 70-mixed-geckolib.sh)"
for n in 1 2; do as $n; cmd "clear @s"; cmd "gamemode creative"; done
as 1
