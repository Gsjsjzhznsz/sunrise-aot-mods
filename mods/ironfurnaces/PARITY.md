# Parity audit: Iron Furnaces

Audited 2026-12-05. Original: Iron Furnaces 4.4.2 (Qelifern, XenoMustache, Astryxion), the version the port was checked against.

**Parity: 91% (53 of 58 rows are Same).**

Same 53, Differs 3, Missing 0, Engine-blocked 2, Untested 0.

Parity is the number of Same rows divided by all rows, rounded to a whole number (53 / 58 = 91.4%). A row without test or in-game evidence is Untested and does not count as Same.

"Same" means the code follows the Java logic and an in-game test on the Windows PC passed. Rows marked **PC 814d486** were re-run on Sunrise Dev 814d486 (native build `native-814d486-00408b00a54b`, launcher 1.3.10) by the scripted runs in [`tests/pc/`](tests/pc/README.md); the check names quoted below are the `PASS` lines in `tests/pc/results/`. The other Same rows were tested in game on earlier Sunrise builds (Dev f8aa80e or older, up to v4.4.10) and their code did not change since.

Runs: `suite-20261205-151355` (122 checks), `config-20261205-151940` (6), `tips-20261205-152024` (tooltip screenshots), `tab-20261205-152506` (creative tab), `sounds-20261205-154023` (furnace sounds, the only run with sound on: master 0.01, blocks 0.5). 4.4.20: `migrate-20261206-075752` (old config migration, 12).

| Area | Feature | Status | Notes |
|---|---|---|---|
| Blocks | Copper Furnace (placement, states, speed and tier from the config) | Same | PC 814d486: "copper_furnace places", "copper_furnace: 180 ticks a smelt", "upgrade_copper", config unit tests. |
| Blocks | Iron Furnace (placement, states, speed and tier from the config) | Same | PC 814d486: "iron_furnace places", "iron_furnace: 160 ticks a smelt"; config run "iron_furnace speed = 100 from the file". |
| Blocks | Silver Furnace (placement, states, speed and tier from the config) | Same | PC 814d486: "silver_furnace places", "silver_furnace: 140 ticks a smelt". |
| Blocks | Gold Furnace (placement, states, speed and tier from the config) | Same | PC 814d486: "gold_furnace places", "gold_furnace: 120 ticks a smelt", "Gold factory (tier 1) runs the middle four rows"; config run "gold_furnace speed = 1 is out of range ... the default 120 stands". |
| Blocks | Crystal Furnace (placement, states, speed and tier from the config) | Same | PC 814d486: "crystal_furnace places", "crystal_furnace: 40 ticks a smelt". |
| Blocks | Emerald Furnace (placement, states, speed and tier from the config) | Same | PC 814d486: "emerald_furnace places", "emerald_furnace: 40 ticks a smelt". Tier 2 as Java's default (the comment there says 1). |
| Blocks | Diamond Furnace (placement, states, speed and tier from the config) | Same | PC 814d486: "diamond_furnace places", "diamond_furnace: 80 ticks a smelt", "Diamond factory runs all six rows, as Java tier 2". |
| Blocks | Obsidian Furnace (placement, states, speed and tier from the config) | Same | PC 814d486: "obsidian_furnace places", "obsidian_furnace: 20 ticks a smelt". |
| Blocks | Netherite Furnace (placement, states, speed and tier from the config) | Same | PC 814d486: "netherite_furnace places", "netherite_furnace smelts all 64 fast (speed 5, x1)". |
| Blocks | Allthemodium Furnace (placement, states, speed and tier from the config) | Same | PC 814d486: "allthemodium_furnace places", "allthemodium_furnace smelts all 64 fast (speed 5, x16)". |
| Blocks | Vibranium Furnace (placement, states, speed and tier from the config) | Same | PC 814d486: "vibranium_furnace places", "vibranium_furnace smelts all 64 fast (speed 3, x32)". |
| Blocks | Unobtainium Furnace (placement, states, speed and tier from the config) | Same | PC 814d486: "unobtainium_furnace places", "unobtainium_furnace smelts all 64 fast (speed 1, x64)". |
| Blocks | Rainbow Furnace | Same | PC 814d486: "million_furnace places", "million_furnace smelts all 64 fast (speed 20, x64)". Generation with one generator of each tier placed by its owner: in game on an earlier build. |
| Blocks | Heater (wireless heat receiver) | Same | In-game on an earlier build: a receiver binds to a transmitter and heats a furnace. |
| Blocks | Smelting speed: Iron Furnace, raw iron with coal | Same | PC 814d486: "iron_furnace: 160 ticks a smelt (3 in 604 ticks)", "no augment: 160 ticks a smelt (5 in 803)". |
| Blocks | Smelting speed of the other tiers | Same | PC 814d486: every tier timed over 604 ticks, within one item of its config speed (copper 180 to obsidian 20). |
| Blocks | Allthemodium, Vibranium, Unobtainium and Rainbow multi-smelt (mult, 64 at once) | Same | PC 814d486: the four "smelts all 64 fast" checks; config run "mult from the file: Allthemodium 16, Vibranium 32, Unobtainium 64 (default), Rainbow 64". |
| Blocks | Experience from smelting; taking a result gives experience and recipes | Same | In-game on an earlier build. |
| Blocks | Experience kept in a broken furnace and given as orbs | Same | In-game on an earlier build. |
| Blocks | Comparator output | Differs | Reads the contents as of the furnace's last tick, so it can trail a change by a tick. Waits on [sunrise-org/sunrise#5473](https://github.com/sunrise-org/sunrise/issues/5473). |
| Blocks | Flames, smoke and furnace sounds | Same | PC 814d486: `sounds-20261205-154023` "a lit furnace crackles (minecraft:block.furnace.fire_crackle, Java animateTick)", "Blasting augment: the blast furnace crackle", "Smoking augment: the smoker smoke" (the game's playing sounds, polled 240 times; no vanilla furnace in range). Flames show on lit furnaces (`tests/pc/shots/tiers-lit-1.png`). |
| Blocks | Light from a lit furnace (including the misc.lightupdates option) | Same | PC 814d486: "a lit furnace gives block light 14 (Java getLightEmission)", "an unlit furnace gives no light"; config run "misc.lightupdates = true: a lit furnace gives no light". |
| Blocks | Loot tables (drops, with stored experience) | Same | PC 814d486: "a broken furnace drops itself and its contents (loot table)". |
| Blocks | Creative tab and the coal advancement | Same | PC 814d486: `tab-20261205-152506` "creative inventory has the Iron Furnaces tab (page 2) and it lists the furnaces" (`shots/creative-tab.png`); "ironfurnaces:coal is not loaded, as in Java 4.4.2" (its file is under `advancements/`, which 26.x does not read, so Java doesn't load it either). |
| Upgrades | Upgrade a vanilla furnace by sneak and right click, facing kept | Same | PC 814d486: "upgrading a vanilla furnace drops its items and makes an Iron Furnace"; facing on an earlier build. |
| Upgrades | The 16 tier upgrade items and their recipes (Copper, Iron, Iron 2, Silver, Silver 2, Gold, Gold 2, Crystal, Emerald, Diamond, Obsidian, Obsidian 2, Netherite, Allthemodium, Vibranium, Unobtainium) | Same | PC 814d486: all 16 used in chains ("upgrade_iron: minecraft:furnace -> ironfurnaces:iron_furnace" ... "upgrade_unobtainium"), and every upgrade recipe without a mod tag crafted in a crafter ("recipe upgrades/... crafts 1"). |
| Upgrades | Recipes of Silver, Allthemodium, Vibranium and Unobtainium parts with the original's empty-tag load conditions | Same | PC 814d486: "recipe rainbow_plating.json: not loaded, its tag c:ingots/silver is empty"; the copper ones load, as under NeoForge ("recipe upgrades/upgrade_copper.json: loaded"). |
| Upgrades | Upgrading keeps the contents; with a blue augment fitted the contents drop (as in Java) | Same | PC 814d486: three "upgrading keeps the contents and augments" checks, and "upgrading with a blue augment fitted drops the contents and keeps the augment" (Java's ItemUpgrade copies the inventory but not currentAugment). |
| Augments | Speed augment | Same | PC 814d486: "Speed augment halves it to 80 (10 in 803)", "Speed augment halves burn time". |
| Augments | Fuel augment | Same | PC 814d486: "Fuel augment slows it to 200 (x1.25)", "Fuel augment doubles burn time". |
| Augments | Blasting augment | Same | PC 814d486: "Blasting augment uses blasting recipes: raw iron at 160 (26.3 blasting cookingtime 200)", "beef has no blasting recipe, stays raw". |
| Augments | Smoking augment | Same | PC 814d486: "Smoking augment cooks beef at 160", "raw iron has no smoking recipe, stays raw". |
| Augments | Factory augment (rows run on power) | Same | PC 814d486: "Diamond factory runs all six rows", "Gold factory (tier 1) runs the middle four rows". |
| Augments | Generator augment (fuel burns into energy) | Same | PC 814d486: "generator burns coal (recipe energy 1600) into RF". |
| Augments | The 12 generator fuels (generator_blasting recipes) | Same | PC 814d486: twelve "generator burns <fuel> (recipe energy N) into RF" checks, each with the recipe's energy. |
| Augments | Augment slots move in place when the page or mode changes | Same | Fixed in v4.4.13, in game on that build. |
| Rainbow | Rainbow Core, Rainbow Plating and Rainbow Coal items and recipes | Same | PC 814d486: "recipe rainbow_core.json crafts 1", "recipe furnaces/million_furnace.json crafts 1", Rainbow Plating not loaded without a silver mod (as in Java), "Rainbow Coal smelts and stays in the fuel slot". |
| Rainbow | A blast leaves the Rainbow Coal, not its core (as in Java) | Same | PC 814d486: "a blast turns the Rainbow Furnace into one Rainbow Coal, not the furnace or its core". Fixed in this version: the furnace no longer drops itself to a blast. |
| Items | Settings Linker copies one furnace's settings to another | Differs | The settings are kept in the item's custom data instead of the original's own item components. Waits on [sunrise-org/sunrise#1243](https://github.com/sunrise-org/sunrise/issues/1243). The copy itself works in game. |
| Items | Wireless Heat Transmitter (bind, energy, 2000 per furnace) | Differs | Works in game, but its energy is kept in the item's custom data instead of an item component ([sunrise-org/sunrise#1243](https://github.com/sunrise-org/sunrise/issues/1243)). |
| Items | Copy item, Heater item, Christmas and spooky items | Same | PC 814d486: "Wrapping Papers wrap a furnace (jovial 2)", "sneaking with the papers in hand does not unwrap", "sneaking with an empty hand unwraps it", "Spooka-lator spookalizes a furnace (jovial 1)", "sneaking with an empty hand cleanses it"; their recipes craft ("recipe item_copy.json", "item_heater.json", "item_xmas.json", "item_spooky.json"). |
| Items | Item tooltips | Same | PC 814d486: `tips-20261205-152024` screenshots (`shots/tooltip-iron_furnace.png`: "Iron Furnace", "Cooktime (160)"); the language file equals Java's en_us line for line (one added key, the guide title); "items show the Java en_us names". |
| GUI | Furnace screen: slot positions as in Java | Same | In-game on an earlier build. |
| GUI | Shift-click moves (whole stack, fuel, augments, hotbar) | Same | In-game on an earlier build. |
| GUI | Config tab: input and output per side, auto input and output | Same | Hopper and side behaviour in game on an earlier build; PC 814d486 "a hopper on top feeds the input and one below takes the results into a chest". |
| GUI | Redstone modes (low, high, ignore) | Same | In-game on an earlier build. |
| GUI | Transmitter screen | Same | In-game on an earlier build. |
| GUI | The bare /ironfurnaces command that opens a menu for the player | Same | PC 814d486: "/ironfurnaces opens the commands menu (GuideME)". A port addition, not in the original. |
| Automation | Hoppers and pipes follow the sides (items capability) | Same | PC 814d486: "a hopper on top feeds the input and one below takes the results into a chest". |
| Automation | Energy capability (factory takes, generator gives) | Same | PC 814d486: "a generator pushes RF out of its output side (bottom) into a factory below (16320 RF)". |
| Multiplayer | A guest's whole-stack shift-click and disconnect right after one | Same | LAN test on an earlier build. |
| Config | Per-furnace speed, tier, generation, mult and energy-tier options | Same | PC 814d486 config run (speed, mult, out-of-range default, lightupdates) and unit tests. |
| Config | Config file name and location compared with the original's | Same | `config/ironfurnaces-common.toml` in NeoForge's sections and key order with Java's ranges and defaults; PC 814d486 config run "the game keeps the Java-format file it was given (not rewritten)" and reads its values. An old release's `config/ironfurnaces.toml` is carried into it (4.4.20; PC run `migrate-20261206-075752`, 12 checks). |
| Integration | JEI: generator recipe cards and catalysts | Engine-blocked | Worked in game on an earlier build with the separate JEI port. The built-in-JEI version can't be installed by the launcher: [sunrise-launcher#729](https://github.com/sunrise-org/sunrise-launcher/issues/729) rejects the optional `jei` dependency. |
| Integration | JEI: animated flame and energy bar on a generator card | Engine-blocked | Now drawn as in Java (flame and bar from `gui/jei`, 300-tick animation, "N RF" tooltip over the bar); not runnable in game until [sunrise-launcher#729](https://github.com/sunrise-org/sunrise-launcher/issues/729) is fixed. |
| Integration | Jade overlay on furnaces (energy, contents) | Same | Screenshot on the page; the Jade port reads the furnaces. |
| Integration | Languages other than English | Same | The original ships only en_us, as does the port (same lines). |
| Recipes | Tag-based recipes use the c: convention tags | Same | PC 814d486: every tag-based recipe crafted in a crafter (`suite-20261205-151355`, "recipe ... crafts 1"). Seeded by Sunrise ([sunrise-org/sunrise#1244](https://github.com/sunrise-org/sunrise/issues/1244), merged). |
