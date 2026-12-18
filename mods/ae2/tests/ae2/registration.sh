#!/bin/bash
# The registration rows of PARITY.md in game: every Block row's id is placed, every Item row's id is given, on this build.
# tests/ingame.sh tests/ae2/registration.sh
if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  exec "$(cd "$(dirname "$0")/../.." && pwd)/tests/ingame.sh" "$0"
fi
. "$KIT_ROOT/tests/ae2/lib.sh"

# The ids come from PARITY.md's Block and Item tables, so the suite follows the rows it re-verifies.
reg_ids(){ python3 - "$KIT_ROOT/PARITY.md" "$1" <<'PY'
import re, sys
want = sys.argv[2]
sec = None
for line in open(sys.argv[1], encoding="utf-8"):
    if line.startswith("## "):
        sec = line[3:].strip()
    m = re.match(r"\| .*? \(`(ae2:[a-z0-9_]+)`\) \|", line)
    if m and sec == want:
        print(m.group(1))
PY
}
accepted(){ echo "$1" | grep -q '"success":true'; }

section "registration: every Block row's id can be placed"
pad 100 100 126 126 100
mapfile -t BLOCKS < <(reg_ids Block)
bad=0; i=0
for id in "${BLOCKS[@]}"; do
  x=$((100 + (i % 12) * 2)); z=$((100 + (i / 12) * 2)); i=$((i + 1))
  out=$(say "setblock $x 100 $z $id")
  if accepted "$out"; then echo "  block $id ok"; else echo "  block $id REJECTED: $(echo "$out" | head -c 200)"; bad=$((bad + 1)); fi
done
if [ "$bad" -eq 0 ] && [ "${#BLOCKS[@]}" -gt 0 ]; then ok "all ${#BLOCKS[@]} Block rows place"; else no "Block rows place" "$bad of ${#BLOCKS[@]} rejected"; fi
shot registration-blocks

section "registration: every Item row's id can be given"
mapfile -t ITEMS < <(reg_ids Item)
bad=0
for id in "${ITEMS[@]}"; do
  out=$(say "item replace entity @s hotbar.0 with $id")
  if accepted "$out"; then echo "  item $id ok"; else echo "  item $id REJECTED: $(echo "$out" | head -c 200)"; bad=$((bad + 1)); fi
done
cmd "item replace entity @s hotbar.0 with minecraft:air"
if [ "$bad" -eq 0 ] && [ "${#ITEMS[@]}" -gt 0 ]; then ok "all ${#ITEMS[@]} Item rows are given"; else no "Item rows are given" "$bad of ${#ITEMS[@]} rejected"; fi
