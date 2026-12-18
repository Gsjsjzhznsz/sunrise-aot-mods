# 0.1.0-alpha.1 (Unreleased)

Not yet released: no tag exists. The manifests already read `0.1.0-alpha.1`, so `cargo sunrise-mod release
0.1.0-alpha.1` is the first release; pre-release versions follow SemVer (`0.1.0-alpha.2`, then `0.1.0-beta.1`).
Targets game 26.3 on Sunrise Dev `814d486a73389a36d02a4e5b1e04e43edd13a439`, the pin in `sunrise-mod.toml`.

Requires Mystical Agriculture (`mysticalagriculture >= 0.1.0-alpha.1`, decision D4: the add-on keeps its own
namespace and uses the parent mod's items by id). Release and install Mystical Agriculture first.

First Sunrise release of Mystical Agradditions (Slice 1, Horizon 0.2.1 parity):

- Six tier-6 crops (Nether Star, Dragon Egg, Gaia Spirit, Awakened Draconium, Neutronium, Nitro Crystal) with their
  crop blocks, seeds, essences, cruxes, crux-gated random-tick growth, bone-meal refusal, and tier-6 harvest drops.
- Insanium Essence and Insanium Farmland (with silk-touch and `explosion_decay` dirt/essence loot table), and five recipes.
- The Dragon Scale and Withering Soul items, with the Wither's 35% Withering Soul drop wired via `living_drops`
  (honouring `minecraft:mob_drops`) and the pure drop rules tested in `src/runtime.rs`.
- `LICENSE` and `LICENSE-NOTICE.md` (MIT) travel in the package.
- Registry page (`page.toml`, `icon.png`) and the release workflow (`.github/workflows/sunrise-release.yml`).

Slice 2 (farmland behaviour, creative tab, tint, config and the Fertilized Essence drop):

- `insanium_farmland_till`: hoe + Insanium Essence + dirt tills to Insanium Farmland (Mystical Agriculture's
  `farmland_till` recipe kind), carried verbatim from 9.0.5.
- The Mystical Agradditions creative tab (`mysticalagradditions:creative_tab`) and the Insanium Farmland item's
  constant tint (`0x40005E`).

Known gaps: the Ender Dragon's Dragon Scale drop is Engine-blocked at Sunrise `814d486` (`living_drops` does not fire
for the dragon), so the Dragon Scale item has no survival drop yet.

Slice 3 (the insanium material chain, tier-6 seed infusion, essence-to-item recipes; carried from 9.0.5):

- Insanium Ingot, Nugget and Gemstone, and the Insanium, Insanium Ingot and Insanium Gemstone Blocks (each drops
  itself, needs no tool, mines with a pickaxe), with their tags and the 18-entry creative tab.
- Recipes: ingot and gemstone from Prosperity material plus two Insanium Essence; the three block recipes and their
  uncraft recipes; ingot uncraft into nine nuggets and recraft; Nether Star Shard and Dragon Egg Chunk from nine
  essence; Nether Star and Dragon Egg from three shards or chunks; three Withering Souls into three Wither Skeleton
  Skulls.
- `nether_star_seeds_infusion` and `dragon_egg_seeds_infusion` (`mysticalagriculture:infusion`, a Prosperity Seed Base
  with four material and four essence) replace the Horizon crafting-grid seed recipes, which no longer craft. This
  needs a Mystical Agriculture build that registers the infusion recipe type.
- Dormant recipes, gated by `neoforge:registered` so they turn on when Mystical Agriculture registers the item and
  are meant to be dropped without an error until then: `insanium_essence` (needs `supremium_essence`), `insanium_essence_uncraft`,
  `insanium_block_combine` (eight `supremium_block` around a `master_infusion_crystal`; gated on `supremium_block`) and
  `dragon_head` (needs `blank_skull`).
  **Until Mystical Agriculture ships supremium, Insanium Essence has no survival source**, so the crux, farmland,
  ingot and gemstone recipes are reachable only with given essence.

Known gaps: the dormant recipes above; the Dragon Scale still has no survival drop, so the Dragon Egg seeds are
reachable only with a given scale; the Gaia Spirit, Awakened Draconium, Neutronium and Nitro Crystal seed recipes are
not carried.

Slice 4 (essence coal, coal blocks and essence apples; carried from 9.0.5, paxels stay out):

- Six essence coals (inferium to insanium) and six essence coal blocks (each drops itself, needs no tool, mines with a
  pickaxe), with fixed burn times of 2400, 4800, 9600, 19200, 38400 and 76800 ticks per coal and nine times that per
  block, the `c:storage_blocks/<tier>_coal` tags and the 36-entry creative tab.
- Six essence apples (always edible, enchantment glint) whose tier-n buffs (Absorption, then Speed, Resistance,
  Regeneration, Strength, Haste, all level II) add `essenceAppleDuration` seconds to any time left, applied through the
  `mysticalagradditions:essence_apple` consume effect; Shift on an apple lists the buffs (`tooltip.mysticalagradditions.buff_line`
  is a key this port adds).
- Common config key `essenceAppleDuration` (default 180, 1 to 2147483647; larger values saturate instead of wrapping).
  A config file written by an earlier alpha keeps the default until the key is added.
- 24 recipes: coal (vanilla coal and two essences), coal block and its uncraft, and apple (golden apple ringed by
  four essences). The prudentium, tertium, imperium and supremium coal and apple recipes (eight) are dormant, gated by
  `neoforge:registered` on their tier's essence, so they turn on when Mystical Agriculture ships it. **Insanium coal and
  apple have no survival source until Mystical Agriculture ships supremium**, because insanium essence has none.

Known gaps: the dormant recipes above (twelve in all with Slice 3's four); paxels (the next slice), ores, buckets and
fluids; the Patchouli guide entry for the apples. Nothing in Slice 4 has been run in game yet.
