# Licence notice

This package is a port of **Extended Industrialization** (`extended_industrialization`), MIT,
Copyright (c) 2024 Swedz. The full upstream licence text is [`LICENSE`](LICENSE), taken verbatim
from the mod's own jar (`extended-industrialization-1.16.5-1.21.1.jar`, `LICENSE`).

## What was carried from the jar

All MIT, and each file is byte-identical to the jar's:

- `assets/extended_industrialization/textures/block/machines/canning_machine/overlay_front.png`
- `assets/extended_industrialization/textures/block/machines/canning_machine/overlay_front_active.png`
- `assets/extended_industrialization/textures/block/machines/canning_machine/overlay_side.png`
- `assets/extended_industrialization/textures/block/machines/canning_machine/overlay_side_active.png`
  (the two `*_active` overlays are carried for a later slice: the machine has no `active` state yet)
- `assets/extended_industrialization/textures/block/machines/solar_panel/{lv,mv,hv}/overlay_top.png`
- `assets/extended_industrialization/textures/block/machines/solar_panel/{lv,mv,hv}/overlay_side.png`
- `assets/extended_industrialization/textures/item/{lv,mv,hv}_photovoltaic_cell.png`

The recipe **numbers** are the jar's, not its files:

- canning (slice 1): `data/extended_industrialization/recipe/canning_machine/*/minecraft/water_bottle.json`
  — 1 glass bottle + 350 mB → 1 water bottle; 1 water bottle → 1 glass bottle + 350 mB, `eu 2`,
  `duration 100`. The recipe JSONs themselves are not packed: at this pin a carried recipe of a type
  no serializer registers is a hard load error, so the table is Rust in `src/runtime.rs` with each
  row's jar path in a comment.
- the cells (slice 2): `EIItems.java:105-107` — LV `32` EU/t, MV `128`, HV `512`, `durationTicks`
  `10 * 60 * 20` = **12,000**, `minimumEfficiency` `0`. That record is the `photovoltaic_cell`
  component's value in `data/extended_industrialization/horizon/item/*_photovoltaic_cell.json`, the
  same shape as `component/PhotovoltaicCell.java`'s codec.
- the panels (slice 2): `SolarPanelMachineBlockEntity`'s `tier.getEu() * 100` EU buffer, the one
  cell slot, the 32-bucket distilled-water tank, and `SolarSunlightComponent`'s day/sky rule and
  parabola (`-t² / 15750000 + 2t / 2625`), reimplemented in `src/runtime.rs`.

The loose block shape (`template: minecraft:iron_block`, hardness 4.0, resistance 6.0,
`requires_tool`, stone sounds) follows Modern Industrialization's `MachineBlock`, which is the block
the mod's machines are; the four loot tables are the jar's, repaired to the 26.3 shape (see
`notes.md`, "Upstream defects fixed").

## What was authored here

- `assets/extended_industrialization/textures/block/{lv,mv,hv}_machine_casing.png` — generated
  16×16 casing plates, reproducible with `python3 tools/gen_casing.py --check`. Upstream's models
  composite the machine on Modern Industrialization's casings through a loader 26.3 does not have,
  and another mod's namespace cannot be referenced from this package.
- the block models, blockstates, item models and 26.3 item definitions, the block and item
  declarations, the creative tab, the tags, the lang file, `src/`, and `tools/`.
