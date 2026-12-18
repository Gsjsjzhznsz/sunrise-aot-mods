# shellcheck shell=bash disable=SC2086
# MP-0: the dedicated server loads the mod, the clients join, and one player's storage is the other's.

section "MP-0: the server has the mod"
mp_console "ae2debug node 0 0 0"
if mp_wait_log "$MP_SERVER_LOG" "$MP_SERVER_PID" "node: no grid" 30; then ok "the server console answers /ae2debug"
else no "the server console answers /ae2debug" "$(tail -3 "$MP_SERVER_LOG")"; fi

section "MP-0: every player is on the server"
as 1
LIST=$(reply list)
for n in "${!MP_SOCK[@]}"; do check "/list names mp$n" "$LIST" "mp$n"; done

section "MP-0: basic interaction"
pad 0 -4 16 12 100
goto 8 101 8
me_network 4 100 0
me_online "mp1's drive is online" $ME_DRIVE
me_insert minecraft:iron_ingot 32 || no "32 iron went into storage" "$(me_iface_items)"
if [ "$MP_CLIENTS" -ge 2 ]; then
  as 2
  goto 8 101 8
  me_open_iface
  check "mp2 opens the interface mp1 built" "$(c screen)" "ME Interface"
  shot boot-interface
  c close >/dev/null; w 3
  same "mp2 counts the 32 iron mp1 stored" "$(me_count minecraft:iron_ingot)" 32
else
  same "mp1 counts the 32 iron it stored" "$(me_count minecraft:iron_ingot)" 32
fi
