# Changelog

## 1.16.12 (2026-12-05)

For Sunrise Dev `814d486`. Parity audit 91% (49 of 54 features the same as Java).

- Packed ice, blue ice and other solid blocks the see-through name list wrongly passed now bar a ride: the block
  above answers `BlockStates::is_suffocating`.
- An elevator above bars a ride when its collision shape is a full cube, whatever its camouflage is made of (glass,
  leaves), as in Java.
- The mining crack is drawn over a camouflage.
- Grass and leaf camouflages take the biome's colour.
- Furnaces, barrels and other blocks with a block entity can be camouflages, as in Java. One drawn only by its own
  renderer (a chest) leaves the elevator unseen, as in Java.
- Breaking, mining, sprinting and landing on a camouflaged elevator throw the camouflage's particles.
- Elevators show their dye's colour on maps (answered by a `map_color` part: the declared colour does not reach maps
  on Dev 814d486).
- Mob spawning on a camouflaged elevator asks `BlockStates::is_valid_spawn` for the mob's type, as the game does.

## 1.16.11 (2026-11-27)

First Sunrise release, from the Horizon port (1.16.10).

- Pinned to Sunrise Dev 2026-11-26 (`ba1f24e`).
- A camouflaged elevator takes its camouflage's shape again, as on Horizon and in Java: a slab makes a half-height
  elevator you stand and arrive on, and the outline is the camouflage's (published on the block entity).
- A camouflage's light is the game's own value for that block, not a fixed list.
- A camouflage is placed by the held block's own placement rule (stairs, logs, slabs, any mod block), as Java's
  `getStateForPlacement`.
- A camouflage follows its neighbours (Java's `updateShape`): a fence, wall or pane camouflage connects to the blocks
  beside it, and again when they change.
- Riding with `useXP` checks the XP within the current level as Java does, and takes it with
  `giveExperiencePoints`; arriving stops the fall (`setDeltaMovement` y = 0).
- With `mobSpawn` on, a camouflaged elevator lets mobs spawn as its camouflage would.
- Crouching with an empty hand on an elevator without camouflage opens its options, as in Java.
- Using an elevator with a block no longer predicts placing it on the client.
- The blocks' loot tables use 26.3's format (no pool `name`, vanilla's `random_sequence`); an elevator still drops itself.
- The W guide has German and Spanish pages and a directional-arrow scene.
