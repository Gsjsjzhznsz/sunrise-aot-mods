# Elevator parity audit

**Parity: 91%** (49 of 54 features the same). Audited 2026-12-05.

Original: Elevator 1.16.6 by VsnGamer (Fabric, Minecraft 26.3). Port: v1.16.12, Sunrise Dev 814d486.
Statuses describe that release. Evidence is from scripted offscreen tests on the Windows PC, 2026-12-05.

The original has no JEI, Jade or guide integration, no commands and no world generation. The port's own GuideME pages
and `/elevatorid` menu are extras and are not counted.

Same: 49 | Differs: 1 | Missing: 0 | Engine-blocked: 3 | Untested: 1

| Area | Feature | Status | Evidence or difference |
|---|---|---|---|
| Blocks | 16 coloured elevator blocks and items: names, textures, models | Same | PC tests 2026-11-27 to 2026-12-05 |
| Blocks | Map colour of each dye | Same | a map over the 16 shows each dye colour (`map_color` part; the declared value does not reach maps on 814d486), screenshot map_colours, PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Blocks | Hardness, blast resistance and wool sounds | Same | breaks by hand as fast as white wool, PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Blocks | Creative tab | Same | Elevators tab with all 16, screenshot creative_tab, PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Blocks | A destroyed elevator drops itself | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Recipes | 16 crafting recipes (wool and ender pearl) | Same | the jar's own files; all load, PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Recipes | 16 redye recipes (any elevator and a dye) | Same | the jar's own files; all load, PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Recipes | `elevatorid:elevators` item tag | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Recipes | `elevatorid:elevators` block tag | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Sounds | Teleport sound and its subtitle | Same | subtitle Elevator used, PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Sounds | Camouflage sound and its subtitle | Same | subtitle Elevator camouflaged, PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Riding | Jump rides up to the next elevator | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Riding | Sneak rides down | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Riding | A solid block on top bars an elevator, glass does not | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Riding | Ice, and a glass or leaf camouflaged elevator, on top bar it | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Riding | Arrival on top of the camouflage's shape (slab) | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Riding | Spectators do not ride | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Riding | Arriving stops the fall | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Riding | Directional elevator turns you and levels the view | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Riding | Plain elevator keeps your view | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Config | `config/elevatorid-common.toml` with the Java keys | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Config | `sameColor` | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Config | `range` | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Config | `activationRange` | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Config | `precisionTarget` | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Config | `resetPitchNormal` | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Config | `resetPitchDirectional` | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Config | `useXP`, with its message | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Config | `XPPointsAmount` | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Config | `mobSpawn`, and the camouflage's own spawn rule | Untested | no monster spawned in the scripted test worlds, not even on the stone control boxes |
| Camouflage | Right-click with a block applies it | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Camouflage | Blocks without collision and other elevators are refused | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Camouflage | Blocks with a block entity (furnace, barrel and so on) | Same | a furnace is taken, PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Camouflage | Placed state follows the held block's rule (log axis, stairs) | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Camouflage | Outline and collision are the camouflage's | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Camouflage | Light of the camouflage | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Camouflage | Redstone signal of a redstone block camouflage | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Camouflage | Redstone wire joins only where the camouflage would | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Camouflage | Fence, wall or pane camouflage follows its neighbours | Differs | one tick after the change; no hook in that update can write the block entity: [sunrise#8074](https://github.com/sunrise-org/sunrise/issues/8074) (PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh)) |
| Camouflage | Sneak-click with an empty hand removes it | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Camouflage | Saved with the world | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Rendering | Shows the held block's model | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Rendering | Smooth lighting and shade brightness | Engine-blocked | drawn by a block entity renderer, not in the chunk: [sunrise#8073](https://github.com/sunrise-org/sunrise/issues/8073), [sunrise#961](https://github.com/sunrise-org/sunrise/issues/961), [sunrise#5081](https://github.com/sunrise-org/sunrise/issues/5081) |
| Rendering | Faces hidden against neighbours | Engine-blocked | [sunrise#8073](https://github.com/sunrise-org/sunrise/issues/8073), [sunrise#961](https://github.com/sunrise-org/sunrise/issues/961), [sunrise#5081](https://github.com/sunrise-org/sunrise/issues/5081) |
| Rendering | Biome tint on grass and leaves | Same | screenshot camo_tint beside the real blocks, PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Rendering | Mining cracks on a camouflage | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Rendering | Break and step particles use the camouflage | Same | break, mine, sprint and landing; screenshot camo_particles, PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Rendering | Other mods' connected textures see the camouflage (`getAppearance`) | Engine-blocked | [sunrise#5081](https://github.com/sunrise-org/sunrise/issues/5081) |
| Options screen | Opens on a right-click with an empty hand | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Options screen | Directional checkbox | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Options screen | Facing buttons | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Options screen | Hide arrow | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Options screen | Remove camouflage button | Same | PC test 2026-12-05 (commit 9a87520, tests/ingame.sh, tests/audit.sh, tests/evidence.sh) |
| Options screen | Arrow drawn on a directional elevator | Same | PC tests 2026-11-27 to 2026-12-05 |
