#!/usr/bin/env bash
# Run in two fresh worlds with the same seed, client options and Dev build.
# SUNRISE_CONTROL=... CTL=... bash tests/perf.sh baseline|drawers OUTPUT
set -euo pipefail
export MSYS_NO_PATHCONV=1
: "${SUNRISE_CONTROL:?set the game control socket}"
mode=${1:?use baseline or drawers}
output=${2:?supply an evidence directory}
case "$mode" in baseline|drawers) ;; *) exit 2 ;; esac
mkdir -p "$output"
ctl() { "${CTL:-sunrise-ctl}" --timeout 70 "$@"; }
cmd() {
    local reply
    reply=$(ctl command "$*")
    if ! grep -Eq '"success"[[:space:]]*:[[:space:]]*true' <<<"$reply"; then
        printf 'Failed command: %s\n%s\n' "$*" "$reply" >&2
        return 1
    fi
}
profile() { ctl profile "$@"; }

ctl wait-ready >"$output/ready.json"
ctl hello >"$output/build.json"
cmd "time set day"
cmd "gamerule advance_time false"
if [[ ${SD_PERF_SHORT:-0} == 1 ]]; then
    cmd "gamerule spawn_mobs false"
fi
cmd "weather clear"
cmd "difficulty peaceful"
cmd "gamemode creative"
cmd "tp @s 304.5 152 310.5 180 0"
ctl wait-ready >/dev/null
# The fresh world may already have air throughout this box.
ctl command "fill 289 149 297 319 165 319 minecraft:air" >"$output/clear.json"
cmd "fill 289 149 297 319 149 319 minecraft:stone"

items=(cobblestone oak_log iron_ingot redstone)
wall() {
    local height=$1 width=$2 x y first second
    if [[ $mode == baseline ]]; then
        cmd "fill 296 150 300 $((295+width)) $((149+height)) 300 minecraft:oak_planks"
        return
    fi
    for ((y=0; y<height; y++)); do
        for ((x=0; x<width; x++)); do
            first=${items[$(((x+y)%4))]}
            second=${items[$(((x+2*y+1)%4))]}
            cmd "setblock $((296+x)) $((150+y)) 300 storagedrawers:oak_full_drawers_4[facing=south]{Qua:1b,Upgrades:[{id:\"storagedrawers:upgrade_status_2\",count:1,Slot:0b}],Slots:[{id:\"minecraft:$first\",count:1,Count:200,Lim:64},{id:\"minecraft:$second\",count:1,Count:90,Lim:64},{id:\"minecraft:$first\",count:1,Count:17,Lim:64},{}]}"
        done
    done
}

idle() {
    local phase=$1
    ctl wait 100 >/dev/null
    ctl bench 8 >/dev/null
    ctl bench 8 raw >"$output/$phase-1.json"
    ctl bench 8 raw >"$output/$phase-2.json"
    ctl command "tick query" >"$output/$phase-tick.json"
    profile start --seconds 30 --no-samples >"$output/$phase-profile-start.json"
    ctl wait 240 >/dev/null
    profile stop >"$output/$phase-profile.json"
    ctl key f1 tap >/dev/null
    ctl wait 2 >/dev/null
    ctl screenshot "$(cygpath -aw "$output/$phase.png")" >/dev/null
    ctl key f1 tap >/dev/null
}

wall 4 8
cmd "tp @s 300.5 150 306.5 180 0"
idle idle-32

# Keep four hoppers transferring into visible containers while the same path
# pans over the wall in both worlds. Vanilla barrels are the transfer control.
for x in 296 297 298 299; do
    if [[ $mode == baseline ]]; then
        cmd "setblock $x 153 300 minecraft:barrel[facing=south]"
    fi
    cmd "setblock $x 154 300 minecraft:hopper[facing=down]"
    cmd "item replace block $x 154 300 container.0 with minecraft:cobblestone 64"
done
profile start --seconds 45 --no-samples >"$output/normal-profile-start.json"
ctl bench 8 raw >"$output/normal.json" &
normal_bench=$!
for _ in 1 2 3 4; do
    ctl move left 1 --sneak >/dev/null
    ctl move right 1 --sneak >/dev/null
done
wait "$normal_bench"
profile stop >"$output/normal-profile.json"
ctl wait 40 >/dev/null
ctl bench 8 raw >"$output/transfer.json"
if [[ $mode == drawers ]]; then
    ctl command "data get block 296 153 300 Slots" >"$output/transfer-drawer.json"
fi
if [[ ${SD_PERF_SHORT:-0} == 1 ]]; then
    exit 0
fi
cmd "fill 296 154 300 299 154 300 minecraft:air"
cmd "fill 296 150 300 303 153 300 minecraft:air"
cmd "tp @s 304.5 156 309.5 180 0"
if [[ $mode == drawers ]]; then
    cmd "fill 296 150 300 311 161 300 storagedrawers:oak_full_drawers_4[facing=south]"
    idle empty-192
    cmd "fill 296 150 300 311 161 300 minecraft:air"
fi
wall 12 16
idle stress-192
