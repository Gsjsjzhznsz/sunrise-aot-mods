# The Undergarden — a ceiling dimension for Horizon

A partial port of **The Undergarden 0.9.6** (quek, MIT) for Minecraft Java **26.3** on Horizon's
SDK (`api = "0.2"`, build `0b14f8ac…`, launcher ≥ 0.2.70). One flat `.hmod` carries the code and
the content.

## What this slice does

- Registers the level **`undergarden:undergarden`** with the jar's dimension type: a bedrock
  ceiling, fixed time, `min_y -64`, height 192, coordinate scale 4, ambient light 0.1, no
  skylight, no raids.
- Carries the jar's **noise settings** as 26.3 data (`worldgen/noise_settings` plus
  `worldgen/material_rule`), so the level's terrain and the mod's **surfaces** — depthrock,
  sediment, deepsoil, coarse deepsoil, the three deepturf blocks, dreadrock, shiverstone — are the
  mod's own.
- Answers its **multi-noise table** for five of the mod's biomes
  (`forgotten_field`, `ancient_sea`, `dense_forest`, `smogstem_forest`, `depths`) through the
  registrar's own `Points` biome source, so the table is data, not a rewrite.
- Carries 14 blocks with their blockstates, models, textures, loot tables, lang, the vanilla tags
  they join and the one pure-data feature family (`deepturf_patch`).
- Carries the one structure whose structure type is vanilla's jigsaw, **`depleted_mine`**, with its
  two template pools, processor list, structure set, biome tags and 18 templates.
- Adds **`/undergarden status`** and **`/undergarden climate …`**, which answer the registered
  level id, the biome and row counts, and one seed-independent cell per row.

## What it does not do (recorded in `notes.md`)

The other 15 biomes, every mob, the Java chunk generator (`undergarden:noise`), the Java carver,
the three `undergarden:bigger_jigsaw` structures, ores, trees, crops, progression and the custom
`effects` id. A Java type the game cannot express is a stated gap, never a vanilla substitute.

## Build and verify

```sh
ports/tools/build-slot.sh run --job undergarden-ladder --port ports/undergarden \
    --step build -- ports/undergarden/tools/check.sh
```

`tools/check.sh` runs `cargo test`, clippy, `cargo fmt --check`, `cargo horizon-mod build`, then
`check` and `fits` on the package, and finally `tools/carry.py --check`, which proves every
carried byte is what the mapping derives from the jar.

`tools/e2e.sh` is the in-game scenario, run by the campaign wrapper, which builds a game at the
SDK pin carrying this package:

```sh
ports/tools/launcher-game.sh run undergarden
```

It ends `PASS` + `EXIT:0` (level entered, ceiling and floor bedrock, the mod's surface in the
column, one of the five carried biomes at the sample cell, `/undergarden status|climate` answering,
and the carried structure placing its smogstem pieces). The same command with `GAME=$CONTROL_GAME`
— the same Nightly without the package — ends `FAIL` + `EXIT:1`. Evidence:
`ports/_shared/evidence/undergarden-e2e/`.

## Licence

MIT (rank 0), read from the jar's `META-INF/neoforge.mods.toml` and from the `LICENSE` at the
source commit that produced it (branch `1.21` @ `6d7f02de`, `Copyright (c) 2019 quek`). Local-only
until the maintainer approves publishing. `LICENSE` and `LICENSE-NOTICE.md` record the provenance.
