# shellcheck shell=bash
# Helpers for the AE2 base suites; sourced by tests/ae2/*.sh after tests/lib/kit.sh and me.sh.

# COMMAND: the command's chat lines, one per line.
ae2say(){ say "$*" | python3 -c 'import json, sys; print("\n".join(json.load(sys.stdin).get("chat", [])))'; }
# COMMAND: the command's `result` number (for `time query gametime`, the tick).
ae2result(){ say "$*" | python3 -c 'import json, sys; print(json.load(sys.stdin).get("result", ""))'; }
gametime(){ ae2result "time query gametime"; }

# POS SLOT INPUTS OUTPUTS: inputs and outputs as "N*item N*item" words.
put_pattern(){
  local at=$1 slot=$2 ins=$3 outs=$4 list part e out=""
  for list in "$ins" "$outs"; do
    part=""
    for e in $list; do part="$part\"${e%%\**}*${e#*\*}|0|0|\","; done
    out="$out$([ -z "$out" ] && echo in || echo out):[${part%,}],"
  done
  cmd "item replace block $at container.$slot with ae2:processing_pattern[custom_data={\"ae2:pattern\":{${out%,}}}] 1"
}

# X Y Z ITEM AMOUNT [less]: begins a calculation at the grid of a position (ITEM is a bare id).
plan_begin(){ local x=$1 y=$2 z=$3 item=$4; shift 4; ae2say "ae2debug plan $x $y $z $item|0|0| $*"; }
plan_poll(){ ae2say "ae2debug plan $1 $2 $3"; }
# X Y Z MAXTICKS: polls every 2 ticks until the plan is no longer calculating; prints "<ticks taken> <last line>".
plan_wait(){
  local x=$1 y=$2 z=$3 max=$4 t0 now line
  t0=$(gametime)
  while :; do
    line=$(plan_poll "$x" "$y" "$z")
    now=$(gametime)
    case "$line" in calculating*) ;; *) echo "$((now - t0)) $line"; return 0;; esac
    [ $((now - t0)) -ge "$max" ] && { echo "$((now - t0)) $line"; return 1; }
    w 2
  done
}
