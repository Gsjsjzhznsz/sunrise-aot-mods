# shellcheck shell=bash
# MP-10 (D2a: GeckoLib on one side only) needs two builds that differ; this checks whether they can exist yet.

section "MP-10: mixed GeckoLib builds"
mpg_count(){ grep -ac -- "$1" "$MP_APP/libmod_ae2.so"; }
mp_over "control: the staged mod's strings are searchable" "$(mpg_count advanced_ae:quantum_helmet)" 0
# Fails once the engine sets feature="geckolib" for its built-in library: write the mixed-build scenario then.
same "the staged mod has no GeckoLib armor code" "$(mpg_count animation.quantum_armor.idle)" 0
skip "MP-10: cargo sunrise-mod at 814d486 never compiles feature=\"geckolib\" for a built-in library, so no two builds differ"
