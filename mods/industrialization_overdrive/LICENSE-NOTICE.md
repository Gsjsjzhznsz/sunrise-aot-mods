# Licence notice — `industrialization_overdrive` (Horizon port)

This package is a **clean-room Rust rewrite** of *Industrialization Overdrive* 1.14.0 by
WhitePhant0m, for Horizon 26.3, and it is distributed under the same **MIT** licence the upstream
mod uses (`META-INF/neoforge.mods.toml`: `license="MIT"`; `LICENSE.md` in the upstream repository,
`Copyright (c) 2024 WhitePhant0m`). The full text is in [`LICENSE`](LICENSE).

What comes from where:

- **Code** (`src/`): written for this port from the behaviour of the artefact — the shell in
  `PyrolyseOvenBlockEntity.initTiers`, the tier data map, the recipe file and the parent's block
  semantics, as `FINDINGS.md` records. No Java was translated.
- **Data** (`data/industrialization_overdrive/recipe/pyrolyse_oven/charcoal_from_logs.json`,
  `data/industrialization_overdrive/loot_table/blocks/pyrolyse_oven.json`): the jar's own files,
  carried as data.
- **Textures** (`assets/industrialization_overdrive/textures/block/machines/pyrolyse_oven/*.png`):
  the jar's own textures, SHA-256
  `0d1de77da8066ccadb9f3f4ed14479a6059075b31045245bd61448c88f3f1088` (`overlay_front`) and
  `77f1000173f9f39205b4c6e46300c102c0c254b4dadfa8a2bf83f3de6b58a560` (`overlay_front_active`),
  carried unchanged.
- **The casing texture and every shell block** are the parent mod's
  (`modern_industrialization`), which this package references by id and does not ship. The oven
  cannot be built without it — the dependency the upstream `neoforge.mods.toml` declares
  (`modern_industrialization [2.5.4, 2.6-)`).
- **The block model** is port-authored (a plain cube, as the parent port's blocks are): the
  upstream model is a JSON file for MI's `modern_industrialization:machine` loader, a client-side
  parent feature that is not ported.
- **`data/minecraft/tags/block/{mineable/pickaxe,needs_stone_tool}.json`** carry this jar's own tag
  entries, with the block id it declares.
