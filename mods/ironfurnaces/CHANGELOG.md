# Changelog

## 4.4.20 (2026-12-05)

- Settings from releases before 4.4.19 carry over: when `config/ironfurnaces-common.toml` doesn't exist yet and the old `config/ironfurnaces.toml` does, every value changed in the old file is written into the new one, clamped into the option's range. Values left at the old defaults take the current ones (Diamond and Emerald Furnaces tier 2). The old file stays in place.
- The README shows the icon, screenshots and parity, and names the current Sunrise pin (Dev 814d486) and the built-in JEI.

## 4.4.19 (2026-12-05)

- The config file is the original's `config/ironfurnaces-common.toml`: NeoForge's sections and key order, its comments, ranges and defaults. A value out of range falls back to the default, as in Java.
- Diamond and Emerald Furnaces are tier 2 (six factory rows), the original's default.
- A blast no longer drops the Rainbow Furnace: it leaves one Rainbow Coal, as in the original.
- JEI generator cards have the original's animated flame and energy bar, with the RF tooltip over the bar.
- The guide's tier, factory and energy pages follow the new defaults (in English, German and Spanish).
- Parity audit: every row now has in-game evidence from scripted runs on the Windows PC (Dev 814d486), kept in `tests/pc/`.
- The 15 recipes for Silver, Allthemodium, Vibranium, Unobtainium and Copper (and the Rainbow Plating) carry the original's `neoforge:tag_empty` load conditions again: Sunrise now reads tags at startup (sunrise-org/sunrise#5491).
- The `c:` tags for copper, iron and gold ingots, diamonds, obsidians, colourless glass and gold blocks come from Sunrise's own seeded tags; the copies in `data/c/` are gone (sunrise-org/sunrise#1244).

## 4.4.13 (2026-11-24)

- Shift-clicking a whole stack empties its slot; the stand-in item that used to fill it is gone.
- Taking a result gives its experience and recipes at once.
- The augment page and the factory and generator modes move the slots in place instead of reopening the screen.
- The recipes now equal the original's; only their load conditions wait for a Sunrise fix (sunrise-org/sunrise#5491).

## 4.4.9 (2026-11-21)

- A newly placed furnace's first screen now shows its slots: items put in or taken out showed only after reopening it.

## 4.4.8 (2026-11-20)

- Updated for Sunrise Nightly 2026-11-20 (`9425651`): furnace and heater screens now attach to their menu types.
- The SDK-built package includes the Apache-2.0 `LICENSE` and `NOTICE`.

## 4.4.7 (2026-11-19)

- Pinned to the Sunrise Nightly of 2026-11-19 (`ed3ac19`): screen tooltips use the new rich-text lines, placement and
  comparator output the new hook signatures.
- The furnaces' loot tables are in 26.3's form, so their drop conditions and functions apply (the Nightly reads only
  that form).

## 4.4.6 (Sunrise)

- The W guide rewritten: 41 short pages covering every furnace tier, upgrades, augments, factories, generators, wireless heat, automation, the config file, and the other mods (AE2, its crafting ETA, Machine Work, JEI). Every item opens its own page with W.
- In English, Spanish and German, with 24 3D scenes and 58 recipe boxes.

## 4.4.5 (Sunrise)

First release for Sunrise (Nightly 2026-11-17, `2d81263`, Minecraft 26.3), moved from the Horizon port.

- Every furnace tier, the Rainbow Furnace, the Heater, augments (speed, fuel, factory, generator, blasting, smoking), factories, generators, the Furnace Transmitter, the Settings Linker and furnace upgrades.
- Auto input and output, side settings, redstone modes and experience, through Sunrise's `ITEMS` and `ENERGY` capabilities, so pipes and other mods' blocks reach the furnaces.
- Flames, smoke and their sounds, light, and the comparator.
- With JEI: the generator categories and catalysts. With GuideME: the W guide.
- With AE2: the crafting ETA reads each furnace's real time per craft (tier, augments, factory rows). With Machine Work: the furnaces answer the shared `machine_work::MACHINE_WORK` capability.
