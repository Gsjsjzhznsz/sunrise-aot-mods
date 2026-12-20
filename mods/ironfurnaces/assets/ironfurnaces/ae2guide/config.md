---
navigation:
  title: Config file
  parent: index.md
  position: 50
  icon: minecraft:writable_book
---

# Config file

Server owners can change the numbers in `config/ironfurnaces-common.toml`, the Java mod's own file (same sections and keys, so a Java file can be copied over); this guide shows the defaults. A value outside its range goes back to its default.

- `[furnaces.iron_furnace]` `speed` (each furnace): ticks per smelt.
- `generation`: generator RF/t.
- `tier`: 0, 1 or 2, for factory rows and buffer (the Rainbow Furnace's is under `million_furnace`).
- `[furnaces.energy]` `tier_0`, `tier_1`, `tier_2`: the buffers.
- `[modded_furnaces.allthemodium_furnace]` `mult` (and Vibranium, Unobtainium): smelts at once, up to 64.
- `[furnaces.rainbow_furnace]` `rainbow_generation`: the Rainbow generator's RF/t.
- `[misc.misc]` `lightupdates = true`: furnaces give no light.
