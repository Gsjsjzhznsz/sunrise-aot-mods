# shellcheck shell=bash disable=SC2034,SC2086
# What a suite reads and clicks on the current player's screen (`as N`); needs lib.sh.

# A joined client gets no command result, so the tick comes from the chat line.
gametime(){ reply "time query gametime" | grep -o '[0-9]\+' | tail -1; }

mp_title(){ c screen | python3 -c 'import json, sys; print(" ".join(t["text"] for t in json.load(sys.stdin).get("title", [])))'; }
mp_kind(){ c state | python3 -c 'import json, sys; print(json.load(sys.stdin)["screen"])'; }
mp_close(){ c close >/dev/null; w 5; }
# N: the open menu's slot N as "item*count" or "empty" (container slots start at 100000).
mp_slot(){ c screen | python3 -c '
import json, sys
s = next((s for s in json.load(sys.stdin).get("slots", []) if s["slot"] == int(sys.argv[1]) and s.get("item")), None)
print("%s*%d" % (s["item"], s.get("count", 1)) if s else "empty")' "$1"; }
mp_carried(){ c screen | python3 -c 'import json, sys; s = json.load(sys.stdin).get("carried"); print("%s*%d" % (s["item"], s["count"]) if s else "none")'; }
mp_have(){ c inventory | python3 -c 'import json, sys; print(json.load(sys.stdin)["counts"].get(sys.argv[1], 0))' "$1"; }
mp_bar(){ c messages 1 | python3 -c 'import json, sys; print(json.load(sys.stdin).get("actionbar") or "")'; }
mp_clear_hotbar(){ local i; for i in 0 1 2 3 4 5 6 7 8; do cmd "item replace entity @s hotbar.$i with minecraft:air"; done; w 3; }
mp_block(){ c block "$@" | python3 -c 'import json, sys; print(json.load(sys.stdin)["state"])'; }
mp_data(){ reply "data get block $*"; }

# FROMX FROMY FROMZ X Y Z: the server puts the player at FROM, which then uses block X Y Z.
mp_use(){ goto "$1" "$2" "$3"; c look-at block "$4" "$5" "$6" >/dev/null; w 3; c interact "$4" "$5" "$6" >/dev/null; w 15; }
# X Y Z SIDE(west|east): uses the part on that side of the cable bus there.
mp_part_open(){
  local from aim
  if [ "$4" = west ]; then from=$(($1 - 2)).5; aim=$1.19; else from=$(($1 + 2)).5; aim=$1.81; fi
  c close >/dev/null; w 3; goto "$from" "$2" "$3.5"; c look-at "$aim" "$2.74" "$3.5" >/dev/null; w 3
  c interact "$1" "$2" "$3" >/dev/null; w 20
}
# X Y Z SIDE=part ...: a cable bus with a fluix glass cable and those parts (1 up, 4 west, 5 east).
mp_bus_cell(){
  local at="$1 $2 $3" nbt='cable:"ae2:fluix_glass_cable"' p; shift 3
  for p in "$@"; do nbt="$nbt,p${p%%=*}:{id:\"${p#*=}\"}"; done
  cmd "setblock $at minecraft:air"; cmd "setblock $at ae2:cable_bus{$nbt}"
}

mp_gui_width(){ c ui | python3 -c 'import json, sys; print(json.load(sys.stdin)["gui_size"][0])'; }
# N: "x y", the top-left of the widget of slot N.
mp_widget(){ c ui | python3 -c '
import json, sys
for w in json.load(sys.stdin)["widgets"]:
    if w["id"] == "slot-%d" % int(sys.argv[1]): print(int(w["bounds"][0]), int(w["bounds"][1]))' "$1"; }
# SLOT DX DY: sets OX OY to the screen's top-left, SLOT's widget being drawn at DX DY inside it.
mp_origin(){
  local x y
  read -r x y <<< "$(mp_widget "$1")"
  if [ -n "${x:-}" ]; then OX=$((x - $2)); OY=$((y - $3)); else OX=0; OY=0; echo "  mp_origin: mp$MP_PLAYER has no slot $1"; return 1; fi
}
# W H: sets OX OY to the top-left of a centred window of that size.
mp_centred(){ read -r OX OY <<< "$(c ui | python3 -c 'import json, sys; w, h = json.load(sys.stdin)["gui_size"]; print(int((w - int(sys.argv[1])) // 2), int((h - int(sys.argv[2])) // 2))' "$1" "$2")"; }
# DX DY [right]: clicks at that offset from OX OY.
mp_click(){ [ "$OX" -gt 0 ] || return 1; c click-at "$((OX + $1))" "$((OY + $2))" ${3:-} >/dev/null; w 5; }
# N: the point of item cell N of the open ME terminal.
mp_term_xy(){ c ui | python3 -c '
import json, sys
n = int(sys.argv[1])
d = json.load(sys.stdin)
for w in d["widgets"]:
    if w["id"] == "slot-0":
        x, y = w["bounds"][:2]
        top = int((d["gui_size"][1] - 2 * (y - 126)) / 2)
        print(int(x - 8) + 16 + 18 * (n % 9), top + 26 + 18 * (n // 9))' "$1"; }
mp_term_click(){ local x y; read -r x y <<< "$(mp_term_xy "$1")"; c click-at "$x" "$y" ${2:-} >/dev/null; w 8; }
# The craft amount and plan sub-screens are centred windows of the offscreen 534x300 GUI.
mp_craft_next(){ c click-at 318 157 >/dev/null; w 40; }
mp_craft_start(){ c click-at 335 238 >/dev/null; w 20; }

# NAME: the screenshot file `shot NAME` writes for the current player.
mp_png(){ echo "$EVIDENCE_STEM-p$MP_PLAYER-$1.png"; }
# PNG_A PNG_B X0 Y0 X1 Y1: pixels of a GUI-pixel box that differ between two frames of one GUI width.
mp_diff(){ python3 - "$(mp_gui_width)" "$@" <<'PY'
import sys
from PIL import Image
gw, a, b, x0, y0, x1, y1 = float(sys.argv[1]), sys.argv[2], sys.argv[3], *map(float, sys.argv[4:8])
a, b = (Image.open(p).convert("RGB") for p in (a, b))
k = a.width / gw
box = (int(x0 * k), int(y0 * k), int(x1 * k), int(y1 * k))
print(sum(1 for p, q in zip(a.crop(box).getdata(), b.crop(box).getdata()) if max(abs(i - j) for i, j in zip(p, q)) > 24))
PY
}
# PNG MODE(water|lava) X0 Y0 X1 Y1: pixels of that fluid's colour in a GUI-pixel box.
mp_fluid_px(){ python3 - "$(mp_gui_width)" "$@" <<'PY'
import sys
from PIL import Image
gw, path, mode, x0, y0, x1, y1 = float(sys.argv[1]), sys.argv[2], sys.argv[3], *map(float, sys.argv[4:8])
im = Image.open(path).convert("RGB")
k = im.width / gw
test = {"water": lambda r, g, b: b > 130 and b > r * 1.5 and b > g * 1.15,
        "lava": lambda r, g, b: r > 180 and 50 < g < 180 and b < 80}[mode]
print(sum(1 for p in im.crop((int(x0 * k), int(y0 * k), int(x1 * k), int(y1 * k))).getdata() if test(*p)))
PY
}
# NAME GOT MIN: passes when the number GOT is above MIN.
mp_over(){ if [ "${2:-0}" -gt "$3" ] 2>/dev/null; then ok "$1 ($2)"; else no "$1" "got [$2], want more than $3"; fi; }
# KEY X Y Z: what the cells of the drive there hold of KEY after a save; unlike me_count it moves nothing.
mp_stored(){
  local key=$1; shift
  cmd "save-all flush"
  mp_data "$@" | python3 -c '
import re, sys
key, total = sys.argv[1], 0
for a, k in re.findall(r"\"ae2:cell\": \{a: \[L; ([^\]]*)\], k: \[([^\]]*)\]\}", sys.stdin.read()):
    for kk, aa in zip([x.strip().strip("\"") for x in k.split(",")], [x.strip().rstrip("L") for x in a.split(",")]):
        total += int(aa) if kk == key else 0
print(total)' "$key"
}
# PNG X Y: how many pixels of the 16x16 slot at GUI point X Y differ from its corners (an item is drawn).
mp_ink(){ python3 - "$(mp_gui_width)" "$@" <<'PY'
import sys
from PIL import Image
gw, path, x, y = float(sys.argv[1]), sys.argv[2], float(sys.argv[3]), float(sys.argv[4])
im = Image.open(path).convert("RGB")
k = im.width / gw
px = lambda dx, dy: im.getpixel((int((x + dx + 0.5) * k), int((y + dy + 0.5) * k)))
base = [sum(c[i] for c in (px(0, 0), px(15, 0), px(0, 15), px(15, 15))) / 4 for i in range(3)]
print(sum(1 for a in range(2, 14) for b in range(2, 14) if sum(abs(px(a, b)[i] - base[i]) for i in range(3)) > 90))
PY
}

# ---- Quantum Armor. KEY [VALUE]: one installed card, switched on, as SNBT.
mp_card_nbt(){ echo "$1:{toggle:1b,value:${2:-1},filter:[],extra:0b}"; }
# PART AE [CARDS]
mp_wear(){
  local item; case $1 in head) item=helmet;; chest) item=chestplate;; legs) item=leggings;; feet) item=boots;; esac
  cmd "item replace entity @s armor.$1 with advanced_ae:quantum_${item}[custom_data={internalCurrentPower:${2}d,\"advanced_ae:upgrades\":{${3:-}}}]"
}
# PART: the worn piece's components as the client has them.
mp_armor(){ c inventory | python3 -c '
import json, sys
for a in json.load(sys.stdin)["armor"]:
    if a["part"] == sys.argv[1]: print(a.get("components") or "")' "$1"; }
# PART KEY: the card's switch, "1", "0" or "none".
mp_card(){ mp_armor "$1" | python3 -c '
import re, sys
m = re.search(r"\b%s:\{[^}]*?toggle:(\d)b" % sys.argv[1], sys.stdin.read())
print(m.group(1) if m else "none")' "$2"; }
mp_armor_ae(){ mp_armor "$1" | python3 -c 'import re, sys; m = re.search(r"internalCurrentPower:([-0-9.E]+)d", sys.stdin.read()); print(float(m.group(1)) if m else -1)'; }
mp_open_config(){
  c key n tap >/dev/null; w 20
  check "mp$MP_PLAYER's N key opens the Quantum Armor Config" "$(mp_title)" "Quantum Armor Config"
}

# ---- ME Requester. ITEM AMOUNT BATCH: fills row 0 of the open block screen (195x212), OX OY at its top-left.
mp_requester_set(){
  cmd "item replace entity @s hotbar.7 with $1 1"; w 3
  c click-slot 7 >/dev/null; w 2; mp_click 33 28; c click-slot 7 >/dev/null; w 2
  cmd "item replace entity @s hotbar.7 with minecraft:air"; w 2
  mp_click 67 28 right; c type "$2" >/dev/null; w 2
  mp_click 110 28 right; c type "$3" >/dev/null; w 2
  mp_click 138 28; w 5
}
# X Y Z: the saved request slot 0 of the requester there.
mp_requester_slot(){ mp_data "$@" | python3 -c '
import re, sys
slots = re.findall(r"\{[^{}]*state: [01]b[^{}]*\}", sys.stdin.read())
print(slots[0] if slots else "no slot")'; }
