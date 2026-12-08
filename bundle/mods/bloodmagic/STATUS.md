# Blood Magic for Sunrise: status (2026-11-29)

Pin 54595dff31 (Sunrise main 8207f6d6aa, rollup 264 + #6984). Build tested: native-54595df-e9066d491272 (profile
`bmmain1`, offscreen, muted, new worlds each run).

## In-game evidence

| Area | Test | Result |
|---|---|---|
| Load | `bmtest.sh`: new world, blocks placed, items given, log read | loads; no Blood Magic warnings or errors (left: engine/guideme `ambient_entity_effect`) |
| Blood Altar | placed, ticked 3 s | `bloodAltar.internalCounter` 28 after 28 ticks |
| ARC | placed, ticked | tanks and progress written to the block entity |
| Routing master | placed, ticked | block entity data present |
| Dungeon blocks | pillar cap, stairs, wall placed | placed with the right shapes; masterroutingnode multipart warning fixed |
| Textures | atlas moved to `assets/minecraft/atlases/blocks.json` | "sprite ... in no atlas" warnings gone |

Still to be shown in game (with screenshots): ARC crafting, flasks, anointments, charges, rituals, routing filters,
HUD, guide pages.

## Performance (budget: 0.1 ms per server tick, 0.1 ms per client frame, no hitch over 1 ms)

Method: `tests/perf.sh` (18 ticking Blood Magic blocks beside the player, `bench 8` with and without them, twice;
20 s server captures with and without) and `tests/perf_types.sh` (20 copies of one type at a time, a 6 s capture each,
`tick_block_entities` ms/tick).

Before the fixes (build e9066d491272):
- Client frame: `bench 8` with/without the scene: 3.24 vs 3.02 and 3.73 vs 3.50 ms cpu avg (round 1 of each run is
  warm-up noise: 4.7 vs 3.3, 6.0 vs 3.6). Frame tick phase 0.47 vs 0.48 ms.
- Server tick: `tick_block_entities` 0.37 → 0.64 ms/tick with the 18 blocks (+0.27 ms, CI +0.18..+0.32), over budget.
- Per type (20 copies, baseline ≈ 0.40 ms): altar 1.37, demon pylon 1.42, master ritual stone 0.81, ARC 0.73, master
  routing node 0.48; every other type 0.40–0.45 (≈ 0).

Fixes: the pylon reads its five chunks' will once a tick (was 25 attachment reads), the ARC compares its `lit`/`type`
properties before looking a state up by name; altar and ritual stone: see below.

After: (pending)

## Known gaps

See README "Not done yet".

## Sunrise Dev 814d486 candidate (2026-12-03)

Source commit: `628b3430df87ec4c2ece0f446a13a95636edaa91`. Benchmark package SHA-256:
`55a6ba734523c537492bf59bfed5c90907ec01796634a2ce1b132df25bda67a5`.

Two 20-second Windows AB/BA pairs with 18 Blood Magic blocks and matching stone stand-ins.

| Run | Client CPU ms/frame | Client CPU p99 | Server block-entity ms/tick |
|---|---:|---:|---:|
| Baseline 1 | 0.785 | 1.784 | 0.033 |
| Candidate 1 | 0.875 | 1.881 | 0.195 |
| Candidate 2 | 0.854 | 1.908 | 0.190 |
| Baseline 2 | 0.738 | 1.651 | 0.032 |
| Candidate 2 with its blocks removed | 1.526 | 2.392 | 0.036 |

The mean paired deltas were +0.1035 ms of client CPU per frame and +0.160 ms per server tick in block entities.
The cleared control independently puts the second scene's block-entity cost at +0.154 ms/tick. The active ARC capture
recorded 0.309 ms/tick in block entities and a maximum client CPU frame of 8.442 ms. The active capture lacked a
matched baseline for hitch attribution, and Windows recorded server spans without stack samples.

The public launcher built the candidate but omitted the built-in Controllers, Video Plus, and GeckoLib folders.
A private copy with the matching Dev built-in content restored ran with the same Blood Magic DLL. The public baseline
reported two content mods while that native copy reported four, so the client comparison also includes differences in
the build's content environment.

Altar crafting and rendering, LP and orb binding across save/reload, Full Spring activation, redstone pause/resume and
structure break, exact-filter routing, and ARC processing/reload passed. The comparator remained unpowered with
bloodstone beneath the altar in both orientations tested. Comparator mode verification remains open.
