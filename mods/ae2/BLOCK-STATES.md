# Why AE2 added 113k block states, and how we cut them (Steps 1–2 done)

The game originally reported 148,810 block states with AE2 + Jade and 35,723 with Jade alone. AE2 added 113,087;
resource loading went 21.5 s → 36.1 s (`load items` 20.8 s → 32.3 s).

Counted from the content's block definitions (`data/ae2/sunrise/block/*.json`): each block's own `state_properties`
times its template's vanilla properties (counting shared property names once). The original total was 113,087,
matching the engine's count exactly; after Steps 1–2 it is **40,084** (**−73,003 states, −64.6%**).

## Where they come from (before → after Steps 1–2)

| Group | Blocks | Before | After | Delta | What they are |
|---|---:|---:|---:|---:|---|
| `hz_fcb*` | 768 | 24,576 | 768 | −23,808 | Legacy shape twins of the cable bus from before W1, kept only so old worlds load. Moved from `skeleton_skull` (32 each) to `beacon` (1 each, `light: 0`). |
| `hz_fcable_*` | 85 | 22,848 | 85 | −22,763 | Legacy smart/covered/glass stand-ins from before W1. Kept on `beacon`; dropped unused `x_*` state properties (migration reads the block id, not state). |
| `hz_fcl*` | 64 | 2,048 | 64 | −1,984 | Legacy light twins from before W1. Moved from `skeleton_skull` (32 each) to `beacon` (1 each, keeping each twin's `light`). |
| Crafting blocks | 8 | 32,256 | 7,808 | −24,448 | Moved off `barrel` (`facing`×`open` = ×12) to `beacon` (`light: 0`). 7 units/storage/accelerator blocks drop both (`crafting_unit` 1,536 → 128; 6× storage/accelerator 18,432 → 1,536). `crafting_monitor` keeps explicit `facing` for its renderer/wrench and drops `open` (12,288 → 6,144). |
| Plain cables | 85 | 10,880 | 10,880 | 0 | Template `chorus_plant` (6 booleans = 64) × their own `x_core` (2). Still used: a cell's cable id, drawing before meshing, and guide scenes. |
| Quantum ring and link | 2 | 12,288 | 12,288 | 0 | `facing` 6 × `power` 2 × `qnb` 4 × six `side_*` booleans 64 × `update` 2. Java's ring and link have `FORMED` only (2 states each). |
| Other AE2 blocks | 130 | 8,191 | 8,191 | 0 | Mostly real properties (controller 432, spatial pylon 360), some with template extras. |
| **Total** | **1,142** | **113,087** | **40,084** | **−73,003** | **Steps 1–2 cut 64.6% of AE2's block states.** |

Three causes, in order of size:
1. **Legacy migration twins: 49,472 → 917 states (−48,555).** They exist only so a world saved before W1 finds its
   blocks; `bus::migrate` then turns each into today's cable bus from its block entity data.
2. **Connected-texture booleans as block states: about 37,000 (Step 3).** Crafting blocks and the quantum ring/link
   have six `side_*` booleans (×64). Java draws these from model data (`IModelData` / `ModelData`, its baked models'
   connected textures), not block states.
3. **Template properties AE2 doesn't use: ×12 on the barrel blocks, ×32 on the skull ones.**
   - Most of the barrel's ×12 was in the crafting row above (cut in Step 2: 32,256 → 7,808).
   - The skull's ×32 was the bulk of the legacy rows (cut in Step 1: 26,624 → 832).

## Plan and status

1. **[Done] Legacy twins: −48,555 states (−42.9%), no gameplay change.**
   - `hz_fcb*` (768) and `hz_fcl*` (64) moved from `minecraft:skeleton_skull` onto `minecraft:beacon` (preserving each
     twin's explicit `light`), reducing 26,624 → 832 states.
   - `hz_fcable_*` (85) dropped their unused `x_*` `state_properties`/`default_state`, reducing 22,848 → 85 states.
   - Save compatibility: every `hz_*` twin remains registered under its exact AE2 block entity type (`ae2:cable_bus`
     via `devices::kind_of` for `hz_fcb*`/`hz_fcl*`, and `ae2:hz_fcable_*` for cable stand-ins; `BE_BLOCKS` binds
     AE2's own block entity types regardless of template). `bus::migrate` does not read any dropped state properties.
   - Better still, a Sunrise block-id alias or remap would let these blocks go entirely. Missing API; file it
     through Missing APIs.
2. **[Done] Crafting blocks off the barrel template: −24,448 states (−21.6%).**
   - All 8 crafting blocks (`crafting_unit`, `crafting_accelerator`, `crafting_monitor`, `1k`–`256k_crafting_storage`)
     moved from `minecraft:barrel` onto `minecraft:beacon` with `light: 0` (no crafting block uses barrel item slots).
   - `crafting_monitor` explicitly declares `facing` (6 values, default `north`) so its blockstate, `monitor_submit`,
     and wrench orientation continue to work while dropping `open` (12,288 → 6,144). The other 7 drop both `facing`
     and `open` (19,968 → 1,664).
   - Save compatibility: all 8 keep their exact AE2 block entity types (`ae2:crafting_*`, `ae2:*_crafting_storage`)
     and NBT layout (`ae2:cpu`, `shown`).
3. **[Planned] Connected textures out of block states: about −19,000 more after step 2, the 1:1 way.**
   - Draw the formed look (the six neighbour sides) from the block entity, as the cable bus already does, or from
     model data once Sunrise has a block-model-from-block-entity API.
   - That API is related to sunrise#6579, the tint-from-block-entity request.
   - Leaves crafting blocks with `formed`/`powered` (and the monitor's `facing`), and the quantum ring/link with
     `formed`: Java's sets.

Steps 1 and 2 brought AE2's added states from 113,087 to 40,084. Step 3 would bring it to roughly 20k: the plain
cables (10,880) and the other blocks' real properties (8,191).
