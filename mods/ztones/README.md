# Ztones for Sunrise

A port of **Ztones** to [Sunrise](https://github.com/sunrise-org/sunrise) (Minecraft 26.3), from GT New Horizons'
1.7.10 rewrite, [Ztones-Unofficial](https://github.com/GTNewHorizons/Ztones-Unofficial) (MIT).

## Alpha status

This alpha targets Sunrise Dev 814d486 (Minecraft 26.3). Garden Soil supports wheat and saplings. Sugar
cane, cactus and bamboo still depend on Sunrise #7250. The optional GuideME integration is unverified on
this build. The mob-spawn test was inconclusive because neither test room spawned mobs.

Across three matched Windows runs, the active server averaged 0.108 ms/tick above control, slightly over
the 0.1 ms budget. Mean active client CPU time was 0.038 ms/frame above control without tracing. With tracing, mean render-thread CPU time
was 0.662 ms/frame above control. The 1 ms hitch target
remains unverified. The longest active CPU frame was 7.30 ms with Ztones and 6.55 ms in control across
the runs. The test did not isolate the source of the spikes or the server overage.

## What's in it

- **36 decorative stones**, each in **16 variants** (576 blocks): Agon, Azur, Bitt, Cray, Fort, Glaxx (see-through),
  Iszm, Jelt, Korp, Kryp, Lair, Lave, Mint, Myst, Reds, Reed, Roen, Sols, Sync, Tank, Test, Tile, Vect, Vena, Zane,
  Zech, Zest, Zeta, Zion, Zkul, Zoea, Zome, Zone, Zorg, Ztyl and Zyth.
- **Changing variants:** hold Left Ctrl and scroll with a stone in hand, or craft it with the Ofanix.
- **Aurora**, **Garden Soil**, three **Flat Lamps** (light 15 panels for any face) and the
  **Booster** pad (Speed IV and a push).
- Items: **Mini Coal** and **Mini Charcoal** (fuel for one item), the **MSG Pill**, **Diamond Zane**, **Splat Axe**,
  **Terrain Eater**, **Totem Tool** and the **Ofanix** (cobblestone and a pocket crafting table).
- Tools turn up in dungeon, mineshaft, temple and village chests, as in the original.
- Ztones blocks declare a no-spawn rule.
- A W guide (GuideME) page for every block and item.

The recipes are the mod's own standalone set (the GregTech-pack recipes need GregTech's items).
`MAPPING.md` lists the 1.7.10 id of every block and item.

## Differences from the 1.7.10 mod

- Each variant is a block of its own (26.3 has no metadata): `Ztones:tile.agonBlock:3` is `ztones:agon_3`.
- Chisel integration and the config file are not ported (no Chisel on Sunrise; the defaults are used).
- The creative tab's icon is Tile ① (the original changes it at random every 4 seconds).
- The Totem Tool also takes the deepslate ores and nether gold ore, which 1.7.10 didn't have.
- New textures (see Art) and a vanilla booster sound.
- Sugar cane, cactus and bamboo still need water or their own ground on Garden Soil until Sunrise asks the soil for
  them too (sunrise-org/sunrise#7250).

## Art

The textures and the icon are **new art made for this port**, not taken from Ztones: drawn from text descriptions only,
with no original pixels, with only each variant's colours following the original. They are this port's own, MIT. The
original Ztones textures and sound are riciJak's (all rights reserved) and are not included; the Booster plays a vanilla
sound (the breeze's jump) instead.

The art is one drop-in layer: `art/MANIFEST.txt` lists its 591 files at their 26.3 paths, and `art/redraw/` holds them.
A resource pack can still replace any texture, and the `ztones:booster` sound event.

## Gallery

In-game captures from the Dev 814d486 candidate used to verify the alpha redraw.

![Translucent Glaxx blocks beside blue patterned stone and colored masonry.](docs/images/glaxx.png)

![Three wall-mounted Flat Lamp variants and a lit panel on an Aurora block.](docs/images/flat-lamps.png)

## Credits

Sunrise port by **Joeypc6**. Ztones-Unofficial by OneEyeMaker and GT New Horizons (MIT). The original Ztones by
riciJak; for the modern, expanded version see [BetterBlockZ](https://modrinth.com/mod/betterblockz).
