# Avaritia for Sunrise

The tree holds **1.100.0-alpha.3** (unreleased: no release is published). It targets Sunrise Dev
`dev-2026-12-02-814d486` on Minecraft 26.3.

> **This is an early alpha.** Parity with the original is **87%**: 174 of the 199 rows of the [parity audit](PARITY.md)
> are Same (checked in game, by unit test or by a stated code check), 14 Differ on purpose or by an observed
> deviation, 4 are Untested, 3 are Missing (not portable: they need mods Sunrise does not have) and 4 are
> Engine-blocked. In game, at commit `7c24ace`, all six suites pass (202, 95, 241, 86, 130 and 64 checks, none
> failed; one skip each in rounds 3 and 4, the Sword of the Cosmos on the Ender Dragon, which the client never
> targets). A first run of `tests/ingame-next.sh` failed 14 checks and a rerun passed 95/0; that is not explained
> (`PARITY.md`, Evidence). The tree itself is `39df0d4`, which adds the small3 lane's changes (the break-drop scatter, the
> Immortal Item lookups, the panel config cleared on join) to `7c24ace`; no in-game run covers them yet. Still open: the
> breaking drops' scatter, the Ender Dragon, and the cosmic shader on inventory, hand and worn items (Engine-blocked at
> this pin). Nothing is released.

End-game crafting for [Sunrise](https://playsunrise.net) (Minecraft Java 26.3): the 9×9 Extreme Crafting Table,
neutronium, singularities, the Infinity Catalyst and Infinity gear.

A port of [Avaritia](https://github.com/GTNewHorizons/Avaritia) by SpitefulFox and TTFTCUTS, in the fork GT: New
Horizons maintains (1.7.10, version 1.100), licensed MIT like the original. See `LICENSE` and `NOTICE`.

## What exists in alpha.1

- The nine blocks, with the original's hardness, resistance, sounds and pickaxe level.
- The ten resources and the twelve singularities, with the original's textures and language files (English, German,
  Russian, Chinese).
- Ultimate Stew, Cosmic Meatballs, the Endest Pearl, the Matter Cluster, the five Infinity tools, the Skullfire
  Sword and the four Infinity armour pieces, as items with their recipes.
- The Dire Crafting Table: a 9×9 grid and its screen, with the original's 9×9 shaped and shapeless matching
  (anywhere in the grid, mirrored, optional catalyst entries). Its recipes are `avaritia:extreme_shaped` and
  `avaritia:extreme_shapeless` files.
- The Compressed and Double Compressed Crafting Tables, the Neutron Collector, the Neutronium Compressor and the
  Matter Cluster Decompressor as blocks (the three machines face the player who placed them).
- The `avaritia:compressor` recipe type and the eleven compressor recipes, as data.
- Seven advancements.
- Options in `config/avaritia.toml`: `craftingOnly`, `endStone`, `bedrockBreaker`, `boringFood`, `endestGriefing`,
  `endestTileGriefing`, `fast`, `stepUp`, `flashyAnimations` and the material switches `copper`, `tin`, `silver`,
  `lead`, `steel`, `nickel`, `enderium`. `craftingOnly`, `endStone` and the material switches choose which recipes
  load.

## Added in alpha.3

- **In-game rounds 3 and 4** (`tests/ingame-round3.sh`, 130 checks, and `tests/ingame-round4.sh`, 64) moved most of the 39
  Untested rows to checked in game: the three machine menus and screens, the compressor's eleven recipe counts, hoppers and
  drops, the World Breaker's hammer mode, knockback, bedrock and drops, the tools' break speeds, the destroyer,
  Nature's Ruin's clearing, the armour's effects, the Gaping Void's damage and particles, heaven arrows, rendering by
  pixel criteria, and the options.
- **Fixes the runs found:** the universium on dropped cosmic items never drew; the Skullfire Sword's tooltip line sat
  below the attribute lines; Nature's Ruin's grass swap and the World Breaker's bedrock break changed only the server;
  every tool's break speed and the destroyer's `canHarvest` were ignored on the client; the bow's pull frames never
  played; Heaven Arrow Punch pushed no player on a dedicated server.
- **Differs closed:** the metal blocks play the stone sounds at pitch 1.5; the Longbow's release works without the
  8-tick workaround; Punch applies to mobs and players; Immortal Item drops are killed only by the void; the Gaping
  Void is world geometry (a sphere and a halo, depth-tested); the recipe panel takes the dedicated server's compressor
  costs and catalyst entries; the catalyst advancement is granted on a craft only. The pulse and halo follow Java's
  Gaussian pulse. One change was reverted: the opener's input-only hoppers (every face still feeds clusters in and
  gives the output out, as 26.3's single item capability allows).
- **Recipe check:** `tools/compare_extreme.py` reads every extreme recipe out of the Java `Grinder` and `Mincer` and
  compares it with the 21 recipe files (21 of 21 match); `make_content.py --check` runs it. The break drops of the
  collector, compressor and Dire table scatter in pieces of 10-30 as `breakBlock` did (code and unit tests only so
  far).

## Added in alpha.2

- **Machines.** The Neutron Collector makes a pile every 7111 ticks. The Neutronium Compressor accumulates blocks into
  a singularity (the eleven `avaritia:compressor` recipes, hoppers feeding the top, progress saved). The Matter
  Cluster Decompressor opens a cluster a stack at a time. Matter Clusters merge on pickup up to 16384. Their three
  menus and screens are written (not yet opened in game).
- **Infinity tools.** The World Breaker's hammer mode (sneak-use toggles it; a 16x15x16 area from a side face; drops
  packed into Matter Clusters; bedrock breaking), the Planet Eater's destroyer mode, Nature's Ruin's tree felling and
  area clearing, the Sword of the Cosmos (kills through totems, blocks while held), the Longbow of the Heavens (rapid
  fire, heaven arrows, a 35-arrow barrage) and the Skullfire Sword's wither skull drops.
- **Infinity armour.** Full-set damage and death immunity, night vision, water breathing and feeding, extinguishing,
  the breastplate's flight and effect removal, the boots' speed, jump and step.
- **Entities.** The Endest Pearl and the Gaping Void (pull, damage, block breaking, collapse), heaven-arrow rain, and
  immortal item drops.
- **Rendering.** The `universium` cosmic shader on dropped items, animated cosmic overlays on items and armour (the
  shader itself cannot run on inventory and hand items at this pin), halo and pulse, two-tint singularities,
  rainbow and SANIC text, the Infinity armour model with wings and the bow's pull frames.
- **Matter Cluster.** Right-click spills the contents in normal stacks; the tooltip shows the counter and, with shift,
  the contents; the names and the icon change at 16384.
- **Recipe panel: not in this release.** Sunrise's built-in JEI still loads with Avaritia (a required dependency) and
  lists Avaritia's items, but from 1.100.0-alpha.5 Avaritia's build does not link it: the Sunrise mod registry's scanner
  refuses a dependency on the SDK's `builtin/jei` crate. So there are no Xtreme Crafting, Xtreme Shapeless or
  Neutronium Compressor categories, no "+" into the Dire table's grid, no per-ore Fractured Ore entries and no
  information pages. The code stays in `src/panel.rs` behind `cfg(avaritia_builtin_jei)` (how to turn it back on:
  `docs/jei-sunrise.md`), and JEI support returns with JEI-Sunrise at the pin bump.
- **Fractured Ores** (`fractured = false` by default), **spawn protection and break vetoes** for the tools' secondary
  breaks and the Gaping Void (on a dedicated server), the **Compressed and Double Compressed Crafting Tables as 3x3
  stations**, the Sword of the Cosmos on other players, and other players' wings.
- Options now read and used: `bedrockBreaker`, `endestGriefing`, `endestTileGriefing`, `fast`, `stepUp`,
  `flashyAnimations`, `boringFood`, `skeletonTypes`, `fractured`, and the compressor's `costModifier` and `costMultiplier` (under `[balance]`).

The Differs that matter most: the compressor's cost base is 1, not GTNH's 0 (which made every singularity free);
the Longbow treats a use as let go 8 ticks after the last use click, because the engine sends no release for a use
the server began (the sword uses the game's own use and needs no workaround); heaven arrows are vanilla arrows
carrying a tag, because Sunrise has no arrow template; and spawn protection is rebuilt from the dedicated server's own
files, because the engine has no ask for it. See [PARITY.md](PARITY.md).

## What the in-game suites cover

The six suites launch the real game client (so they need the GPU the game does; two also start a dedicated
server with two clients), drive it through the pinned build's `sunrise-ctl`, and write a log under `tests/results/`.
At commit `7c24ace` on Sunrise Dev `814d486` all six passed, with none failed and one skipped in each of the last two.

**`tests/ingame.sh`** (alpha.1 content): 202 checks (`tests/results/ingame-7c24ace.log`). It runs in creative mode on a
test-terrain world and checks:

- that every `avaritia:` texture loads, the nine blocks place from the player's hand and the three machines face the
  placer, all 37 items can be given;
- the Dire Crafting Table: it opens its 9x9 menu; all 19 extreme recipes craft their result (the Endest Pearl without
  end stone after a relaunch with `endStone = false`); a recipe one cell short gives nothing; a grid filled by clicks
  crafts; the Infinity Catalyst's optional entries follow the `copper` switch and tag members;
- the grid rules of the original's table: repair, remainders, shift-click and no free craft (see PARITY.md);
- that the blocks, their facing and a table's grid survive a save, quit and relaunch.

**`tests/ingame-next.sh`** (machines, gear, entities, rendering): 95 checks (`tests/results/ingame-next-7c24ace.log`; its first run failed 14 and a rerun passed, see `PARITY.md`).
It runs mostly in survival and checks the collector, the compressor (including progress across a relaunch and a
relaunch with `costMultiplier = -1`), Matter Cluster merging, the opener, the hammer, the destroyer, tree felling, the
Skullfire Sword, the Sword of the Cosmos, the armour's immunity and flight, the Longbow's barrage, the Endest Pearl
and Gaping Void (and `endestGriefing = false`), and immortal items. It also takes screenshots
(`tests/results/screens/`).

**`tests/ingame-coverage.sh`** (the rows the two above leave open): 241 checks (`tests/results/ingame-coverage-7c24ace.log`).
The nine blocks mined in survival with the right and the wrong tool (time, drop, sound), explosion resistance, the
Compressed Crafting Tables as 3x3 stations, every vanilla-grid recipe, Star Fuel, the Infinity tools' durability and
every gear attribute, the twelve singularities, the item names and tooltips in four languages, the advancements, and
`craftingOnly`, `boringFood` and the material switches (four launches).

**`tests/ingame-round2.sh`** (the round-2 features, four phases): 86 checks (`tests/results/ingame-round2-7c24ace.log`).
The Matter Cluster's spill, names and tooltip, the compressor's shift-click, a broken opener, the sword's death
messages and tooltip, the breastplate's cure, the Gaping Void's fullscreen fade, the singularity tint, `skeletonTypes`,
Fractured Ores, the recipe panel with JEI switched on, and, on a dedicated server with an op and a non-op client, spawn
protection against the hammer, the sword on a creative player and on a player in full Infinity, and other players'
wings. Screenshots go to `tests/results/screens/round2/`.

**`tests/ingame-round3.sh`** (the rows that were Untested, four launches): 130 checks and one skip
(`tests/results/ingame-round3-7c24ace.log`). The machines' menus and screens, the compressor's eleven recipe counts,
hoppers, the drops of a broken compressor and collector and progress dropped on load, the World Breaker's hammer mode,
knockback, bedrock breaker, x4 drops and break times, the destroyer on cobblestone and netherrack, Nature's Ruin's
clearing, the Skullfire tooltip, the helmet, leggings, boots and death immunity, the Gaping Void's damage, sound and
particles, heaven arrows' children, cleanup and save, the Wither (the Ender Dragon is the skip), pixel criteria for the
universium, halo and pulse, rainbow text, armour model, wings and bow frames, the options `bedrockBreaker`, `stepUp`,
`fast`, `flashyAnimations`, `endestTileGriefing`, `craftingOnly`, `endStone` and `boringFood`, and the recipe panel's
cards under those options. Screenshots go to `tests/results/screens/round3/`.

**`tests/ingame-round4.sh`** (the differs and render3 changes, three phases): 64 checks and one skip
(`tests/results/ingame-round4-7c24ace.log`). The metal blocks' sounds, the Cluster Opener's hoppers, Heaven Arrow
Punch on mobs, a player and a shield, the Longbow's release and rapid fire, sword rain off, Immortal Item against
fire, lava, cactus, TNT, the void and `/kill`, the catalyst advancement, the Gaping Void's geometry and fade,
the universium on dropped items, the bow's pull frames, the halo pulse, JEI's lookup of the Neutronium Ingot, and, on a
dedicated server with two JEI clients whose own configs differ, the server's compressor cost and catalyst entries
in both panels. Screenshots go to `tests/results/screens/round4/`.

Screenshots are observations; `PARITY.md` counts one as a pass only where the evidence file states what the shot must
show (and says `by eye`). Notes for each suite are in `tests/results/PARITY-evidence-*.md`.

To run them, with nothing else using the game directory, the control socket or (for the last) the server port:

```sh
tests/ingame.sh            # writes tests/results/ingame-<short commit>.log; exit status 1 on any FAIL
tests/ingame-next.sh       # writes tests/results/ingame-next-<short commit>.log and tests/results/screens/*.png
tests/ingame-coverage.sh   # writes tests/results/ingame-coverage-<short commit>.log and screens/coverage-*.png
tests/ingame-round2.sh     # writes tests/results/ingame-round2-<short commit>.log and screens/round2/*.png
tests/ingame-round3.sh     # writes tests/results/ingame-round3-<short commit>.log and screens/round3/*.png
tests/ingame-round4.sh     # writes tests/results/ingame-round4-<short commit>.log and screens/round4/*.png
PHASES="1 2" tests/ingame-round2.sh   # round 2 can run some of its phases only (default: 1 2 3 4)
```

Each launches the game itself (`ingame.sh` twice, `ingame-next.sh` three times, `ingame-coverage.sh` four times,
`ingame-round2.sh` three times and a dedicated server, `ingame-round3.sh` four times, `ingame-round4.sh` twice and a
dedicated server with two clients): the later launches check what the earlier one saved, with a
changed config. All use the `sunrise-ctl` of the pinned Sunrise Dev build. The environment variables `CTL`, `SOCK`,
`GAME_DIR`, `RESOURCES` and `WORLD` override their defaults (each suite has its own default socket, game directory
and world, and the world is deleted and made afresh each run; `ingame-round2.sh` also takes `SOCK2`, `SERVER_DIR`,
`PORT` and `PHASES`; check the script headers for the others). Run one at a time. `python3 tools/parity_counts.py` counts the rows of `PARITY.md` by status.

## The W guide

With the optional GuideME library installed (mod id `guideme`, `^0.1`), hold
the mouse over any Avaritia item in a container screen and press **W** to open its page; `/guideme avaritia` opens the
guide's start page, and the main menu of `/guideme` lists it among the installed guides. The guide is files only
(`assets/avaritia/ae2guide/`, written by `tools/make_guide.py`, with no Rust link and nothing in `Cargo.toml`) and is
English. It covers getting started, the Dire Crafting Table and the extreme recipes, the compressor and the twelve
singularities, the Infinity Catalyst and Ingot, every tool and armour piece, the Endest Pearl and Gaping Void, the
Matter Cluster and its decompressor, Fractured Ores and the options. It is an addition of this port and is not counted
in the parity rows. Its drawing in game is not yet checked (no suite opens it); `tools/make_guide.py --check` is one of
the build gates below.

## What does not exist yet

- Not portable, so Missing in `PARITY.md`: the Thaumcraft, Botania and GregTech compatibility of the armour, the other
  compatibility switches, and AE2 fluid drops from the Matter Cluster Decompressor.
- The cosmic shader on inventory and hand items and on worn armour (Engine-blocked at this pin: the workaround is
  animated overlay sprites, whose look has not been confirmed), and distinct Heaven Arrow entities (Engine-blocked:
  vanilla arrows carry a tag instead).
- Checks still to run (Untested rows): the break drops of the Neutron Collector, the Neutronium Compressor and the Dire
  Crafting Table after the scatter change (code and unit tests only), and the Sword of the Cosmos on the Ender Dragon
  (the client never targets it, so the check could not be made; the Wither part passed). Also not run, and noted in the
  rows: the sound pitch of the metal blocks, a protected Immortal Item spawned as loot, the panel against a server
  without the sync channel, and the whole small3 change set in game.
- Deliberately or observed different (Differs): see PARITY.md for each, among them the compressor's cost base, the
  opener's one stack at a time and every face feeding and draining, spawn protection rebuilt from the server's files,
  the cosmic shader on dropped items (a faint camera-facing patch offset from the item, not drawn on its mask), and the
  JEI cards' look.

## Singularities with no source item on a plain Sunrise install

Avaritia's recipes take other mods' metal blocks. As in the other Sunrise ports, those become `c:` tags, and a tag
works only where something is a member of it. On a plain Sunrise install:

| Singularity | Input | Source on plain Sunrise |
|---|---|---|
| Iron, Golden, Lapis, Redstone, Nether Quartz | the vanilla block | yes |
| Copper | `c:storage_blocks/copper` | yes (the vanilla copper block) |
| Tin | `c:storage_blocks/tin` | **none** |
| Leaden | `c:storage_blocks/lead` | **none** |
| Silver | `c:storage_blocks/silver` | **none** |
| Nickel | `c:storage_blocks/nickel` | **none** |
| Enderium | `c:storage_blocks/enderium` | **none** |
| Clay | | no recipe in the original either |

The Infinity Catalyst's recipe takes each material's singularity only when its tag has members, as the original did
for the materials it found. Steel, dark steel and compressed iron have empty tags too. The `Gregorizer` recipes (the
original's GregTech mode) wait for a GregTech port. GTNH's own extreme recipes, which NewHorizonsCoreMod adds, are not
Avaritia's and are not included.

## Standalone defaults

This is a standalone Avaritia, not a GT: New Horizons pack build. Where the GTNH fork changed the original for its
pack, the owner chose standalone Avaritia's behaviour (SpitefulFox Avaritia 1.13); see
[docs/standalone-audit.md](docs/standalone-audit.md).

- **Compressor costs** are standalone Avaritia's counts, in blocks: iron 400, gold 200, lapis 400, redstone 500,
  quartz 300, copper 400, tin 400, lead 300, silver 300, nickel 400 (Enderium keeps 608). `[balance]` in
  `config/avaritia.toml` scales them: the cost is `(count + costModifier) * (1 + costMultiplier)`, at least 1, so
  `costMultiplier = 2` triples every cost and `17` puts iron (7200) and redstone (9000) near the GTNH grind.
  GTNH's exact counts (iron and redstone 7296, gold, lapis and quartz 1215, copper, tin, lead and nickel 3648, silver
  7296) ship as an optional world data pack, [`extras/datapacks/gtnh-costs`](extras/datapacks/gtnh-costs/README.md).
- **Record Fragment**: any music disc (the `avaritia:music_discs` item tag, every vanilla disc; data packs can add
  more) in a crafting table makes eight, and the Infinity Catalyst takes one, as in standalone Avaritia.
- **Table-only mode** (`craftingOnly = true`) loads only the recipes the original kept before its early return: the
  Diamond Lattice, the Crystal Matrix Ingot, the compressed crafting tables and the Dire Crafting Table. A survival
  player can still make the Dire table; everything else (extreme, compressor, food and Record Fragment recipes) is for
  the pack to add.
- **Matter Cluster** capacity stays at the fork's 16384.
- **Optional content kept for packs**, not needed by the standard progression: the Neutronium Gear (four Neutronium
  Ingots around a stick), the Star Fuel item (no recipe or fuel value, as the original's was commented out) and the
  Clay Singularity item (no compressor recipe; the original needed Botania or Mekanism for one).
- **Material switches** (`[materials]`, all on): `copper`, `tin`, `silver`, `lead`, `nickel` and `enderium` switch a
  singularity's compressor recipe and its catalyst entry, and each also needs a member in
  `c:storage_blocks/<material>`; `steel` switches the catalyst's steel block (`c:storage_blocks/steel`). The
  `[compatibility]` switches add a Tartarite ingot (`c:ingots/tartarite`, `metallurgy`), a compressed iron block
  (`c:storage_blocks/compressed_iron`, `numanuma`) and a dark steel block (`c:storage_blocks/dark_steel`, `darksteel`).
  Any mod or data pack can fill these tags.
- **Griefing options**: `bedrockBreaker` (the World Breaker breaks bedrock), `endestGriefing` (the Gaping Void breaks
  blocks) and `endestTileGriefing` (it also breaks block entities such as chests) are all on by default, as in the
  original. Turn `endestTileGriefing` off to keep containers safe. Spawn protection and break vetoes apply either way.
- **Fractured Ores** are off by default (`fractured = false`). On, the World Breaker turns the drops of self-dropping
  `#c:ores` blocks into Fractured Ores. The original offered it for worlds without RotaryCraft; here it needs no
  other mod.
- **Skullfire Sword** wither skull drops match exact entity ids (`skeletonTypes`, the skeleton and the wither
  skeleton by default). The original matched the 1.7.10 skeleton class, which both shared; add other ids (a stray, a
  modded skeleton) to include them.

## Differences

Differences from the original are listed in [PARITY.md](PARITY.md), changes in the [changelog](CHANGELOG.md), and old
ids in [MAPPING.md](MAPPING.md). The compatibility modules (Thaumcraft, Blood Magic, Forestry, Botania, Tinkers'
Construct, Draconic Evolution, MineTweaker) are left out until those mods exist on Sunrise. Fractured Ores are in, off
by default (`fractured = false`).

## Layout

- `orig/`: the original's resources (not shipped); `tools/make_content.py` writes `assets/` and `data/` from them.
- `ref/`: local reference clones (not committed; see `ref/README.md`).
- `src/`: the Rust, mirroring the Java class by class: `crafting.rs` (9×9 matching), `dire.rs` (the table's block
  entity and menu), `screen.rs`, `machines.rs`, `collector.rs`, `compressor.rs`, `cluster.rs`, `opener.rs`,
  `machine_screens.rs`, `gear/` (tools, sword, bow, armour, area shapes), `heaven.rs`, `gaping_void.rs`,
  `immortal.rs`, `scatter.rs`, `fractured.rs`, `protection.rs`, `panel.rs` (the JEI integration; the built-in JEI's plugin is off in release builds), `transfer.rs` (a recipe viewer's "+" into the Dire table), `compressed.rs`, `render/`
  (universium, halo, armour layer), `text.rs`, `items.rs`, `config.rs`.
- `tests/`: `ingame.sh`, `ingame-next.sh`, `ingame-coverage.sh`, `ingame-round2.sh`, `ingame-round3.sh` and
  `ingame-round4.sh`, the in-game suites driven through
  `sunrise-ctl`, and their logs, screenshots and evidence notes in `tests/results/`.
- `docs/`: `engine-checks.md` (what the pinned engine can and cannot do) and `issues/` (draft engine issues).

## Build

```sh
cargo sunrise-mod build
cargo test    # 153 unit tests
python3 tools/make_content.py --check
python3 tools/make_cosmic.py --check
python3 tools/make_guide.py --check
```
