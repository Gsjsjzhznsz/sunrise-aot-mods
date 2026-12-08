# 1.100.0-alpha.5 (2026-12-08)

The manifests are still stamped `1.100.0-alpha.4`; `cargo sunrise-mod release 1.100.0-alpha.5` bumps them when the
release is approved. Targets Sunrise Dev `dev-2026-12-02-814d486`.

Why: release 1.100.0-alpha.4 failed the Sunrise mod registry's scan (sunrise-org/sunrise-mods PR #845) with one hard
failure, `non-crates-io: Cargo.toml: jei references the generated SDK outside its mod API crate`. The registry's
scanner accepts only the SDK's `sunrise-mod-api` crate as a path dependency under `.sunrise/sdk`, so the link to the
built-in JEI (`.sunrise/sdk/api/builtin/jei`) is refused.

JEI:

- Avaritia no longer links Sunrise's built-in JEI. JEI is still a required dependency (`jei = ">=0.5"`), so it loads
  with Avaritia and its ingredient list shows Avaritia's items, but Avaritia adds nothing to it: no Xtreme Crafting,
  Xtreme Shapeless or Neutronium Compressor categories, no "+" into the Dire Crafting Table, no per-ore Fractured Ore
  entries, no information pages, no click areas on the table's and compressor's screens.
- The code stays, behind `cfg(avaritia_builtin_jei)` (off by default): the dependency line in `Cargo.toml` plus that
  cfg turn it back on (`docs/jei-sunrise.md`, "Re-linking the built-in JEI"). JEI support returns with JEI-Sunrise at
  the pin bump; that route (feature `jei`, `src/jei_sunrise.rs`, `src/jei_cards.rs`, the `assets/avaritia/jei` files)
  is unchanged.
- The Xtreme Crafting card's frames on all 81 grid cells, the empty ones too (from the alpha-5 branch, `8ad614c`), are
  part of the built-in plugin and so dormant without the link.
- Not affected: the Dire Crafting Table, its `menu_transfer` part and the server half of `avaritia:dire_transfer`, the
  compressor, the `avaritia:panel_config` sync, the guide and the menus.
- The registry page drops its two JEI screenshots (six remain) and no longer claims recipe cards in JEI.

Unit tests: 171 (9 built-in-JEI-only tests compile out with the code; 180 with the cfg on).

# 1.100.0-alpha.4 (tagged 2026-12-08; not listed: failed the registry scan, see alpha.5)

Unreleased. The manifests are still stamped `1.100.0-alpha.3`; `cargo sunrise-mod release 1.100.0-alpha.4` bumps them
when the release is approved. Targets Sunrise Dev `dev-2026-12-02-814d486`. Parity is 89% (181 of 204 rows Same,
13 Differs, 3 Missing, 1 Untested, 6 Engine-blocked; see `PARITY.md`), judged against standalone Avaritia where the
owner chose it and against native JEI for the recipe screens.

A standalone mod, not a GTNH-pack build (`docs/standalone-audit.md`):

- Compressor costs default to the original Avaritia counts (iron 400, gold 200, lapis 400, redstone 500, quartz 300,
  copper 400, tin 400, lead 300, silver 300, nickel 400; enderium 608). `[balance]` scales them; GTNH's counts ship as
  the optional data pack `extras/datapacks/gtnh-costs/`.
- The Record Fragment is back: any music disc makes 8, and the Infinity Catalyst needs one.
- Table-only mode (`craftingOnly`) keeps the Diamond Lattice and Crystal Matrix Ingot recipes, so survival can finish.

JEI:

- JEI is a required dependency (`jei = ">=0.5"`) and loads with Avaritia.
- Native JEI cards for Extreme Crafting and the Neutronium Compressor; "+" fills the Dire Crafting Table's grid;
  one entry per Fractured Ore; information pages.
- JEI-Sunrise (the separate JEI mod that replaces Sunrise's built-in one after `814d486`) is supported through data
  files and code behind the `jei` feature, switched on at the next pin bump (`docs/jei-sunrise.md`). Untested in game.

Also: Fractured Ores show their own ore's texture inside the fracture; the vanilla ore colour table is gone. The package
holds only what the game and the launcher's build need (633 files, 910 KB); page, icon and licence
(`MIT AND LGPL-3.0-only`, see `NOTICE`) are filled in for the Sunrise mod registry (`docs/releasing.md`).

In game at `4c04ae0` on `814d486`, offscreen, none failed: `ingame` 202, `ingame-next` 95, `ingame-coverage` 254,
`ingame-round2` 86, `ingame-round3` 130 (1 skipped), `ingame-round4` 64 (1 skipped), `ingame-round5` 34,
`ingame-universium` 13, `ingame-fractured-look` 30, `ingame-jei` 33, `ingame-standalone` 80. The skips are the
Ender Dragon (sunrise#8279; our fix, PR #8280, awaits review). 178 unit tests pass.

# 1.100.0-alpha.3

Unreleased: no release is published. The manifests (`Cargo.toml`, `sunrise-mod.toml`) are stamped `1.100.0-alpha.3`.
Targets Sunrise Dev `dev-2026-12-02-814d486`. Parity is 87% (174 of 199 rows Same, 14 Differs, 4 Untested, 3 Missing,
4 Engine-blocked; see `PARITY.md`), up from 67% at alpha.2.

In game, all six suites at commit `7c24ace` on `814d486` (alpha-3 `69ee6f7` plus the Heaven Arrow Punch fix), none failed:

| Suite | Checks | Log |
|---|---|---|
| `tests/ingame.sh` (alpha.1 content) | 202 | `tests/results/ingame-7c24ace.log` |
| `tests/ingame-next.sh` (machines, gear, entities, rendering) | 95 | `tests/results/ingame-next-7c24ace.log` |
| `tests/ingame-coverage.sh` (blocks, resources, singularities, options, languages, advancements) | 241 | `tests/results/ingame-coverage-7c24ace.log` |
| `tests/ingame-round2.sh` (round-2 features, JEI, a dedicated server with two clients) | 86 | `tests/results/ingame-round2-7c24ace.log` |
| `tests/ingame-round3.sh` (the 39 Untested rows of alpha.2, four launches) | 130 (1 skipped) | `tests/results/ingame-round3-7c24ace.log` |
| `tests/ingame-round4.sh` (the Differs and rendering changes, a dedicated server with two JEI clients) | 64 (1 skipped) | `tests/results/ingame-round4-7c24ace.log` |

The skipped check in rounds 3 and 4 is the Sword of the Cosmos on the Ender Dragon: the client's crosshair never picks
it, so the hit cannot land through the control socket. The first `tests/ingame-next.sh` run at `7c24ace` failed 14
checks (Nature's Ruin's checkerboard felled 4934 blocks, then the totem kill, the sword's blocking, the breastplate's
flight and the Longbow's checks in the same world) in paths the Punch fix does not touch; an immediate rerun passed
95/0, as did the runs at `69ee6f7` and `36157ce`. It is kept as `tests/results/ingame-next-7c24ace-run1.log`, not
reproduced and not explained, under investigation. 144 unit tests pass (`cargo test`).

The tree this entry describes is `39df0d4`: `7c24ace` plus the small3 lane's changes (`2ae43c8`, `65b0278`, `f70f18b`,
`a244de8`), which the suites have not run. Their rows say so in `PARITY.md`.

Fixed, found by the in-game runs and the reviews (one commit each):

- Universium: the overlay never drew on dropped cosmic items, because the client has no item entity reference; it now
  reads the item from the client replica's NBT (`b01774c`, `050e150`).
- Skullfire Sword: the description line sat below the attribute lines; it goes right under the name (`3841394`).
- Nature's Ruin's grass-to-dirt and the World Breaker's bedrock-to-air changed only the server; the blocks are now
  sent to the clients (`9d28aa0`).
- The tools' break speeds and the destroyer's `canHarvest` were ignored on the client that times the break; the hooks
  now read the main hand through `LivingRef` (`872577d`: the hammer on obsidian took 172 ticks and the destroyer on
  stone 151 before; now 126 against Java's 120, and 7 against 4).
- Infinity Bow: the pull frames never played because the client-side `use_item` skipped the engine's use start; the
  override and the Longbow's 8-tick release workaround are gone (`7a61e30`). The halo's pulse was too small to show; it
  is Java's Gaussian, `N(0.95, 0.15^2)` clamped to [0.65, 1.25] (`7a61e30`).
- Heaven Arrow Punch pushed no player on a dedicated server, because Sunrise's damage event has no direct entity for a
  player victim; the pending hit is now matched by its victim (`7c24ace`).

Differs closed (the audit of all twenty is `tests/results/PARITY-evidence-differs.md`):

- The five metal blocks play 26.3's stone place and break sounds at pitch 1.5 (`c694c18`; the pitch is code, not
  observed).
- Heaven Arrow Punch is applied after an accepted hit, as Java's impulse (`f96f899`, `7c24ace`).
- Immortal Item drops are killed only by the void (`82fc1e8`).
- The Infinity Catalyst advancement is granted by a craft, not by `/give` or pickup (`bd0f300`).
- The recipe panel takes the dedicated server's compressor costs and catalyst entries through a configuration payload
  that is cleared on disconnect and on a join that reaches configuration (`d2b0d77`, `f70f18b`).
- The Gaping Void is world geometry: a depth-tested sphere and a halo billboard replace the atlas disc and the
  hemisphere mesh (`fbed26d`).
- The Longbow's release works (`7a61e30`); rapid fire and release run in game.

Reverted: the Cluster Opener's input-only hoppers (`2ff061f`, reverted by `cf45f3e`): on 26.3 one item capability
serves hoppers and pipes alike, and a hopper below pulled clusters back out unopened. Every face feeds clusters in and
gives the output out; that Differs row stays. The Differs that stay, and the universium on dropped items (a faint
camera-facing patch offset from the item, not on its mask; now a Differs row), are in `PARITY.md`.

Added:

- `tests/ingame-round3.sh` and `tests/ingame-round4.sh`, with their logs, screenshots (`tests/results/screens/round3/`
  and `round4/`) and evidence notes.
- `tools/compare_extreme.py`: every extreme recipe is read out of the Java `Grinder` and `Mincer` and compared item by
  item with the 21 recipe files (21 of 21 match, no differences); `make_content.py --check` runs it when `ref/` exists
  (`a244de8`).
- Break drops of the Neutron Collector, the Neutronium Compressor and the Dire Crafting Table scatter in pieces of
  10-30 with `nextGaussian() * 0.05` motion, as Java's `breakBlock` (`src/scatter.rs`, `2ae43c8`; unit tests only).
- Immortal Item asks its tag on the join and when the item changes, not every tick, and decides again after a tag
  reload (`65b0278`).

Not yet: the break drops' scatter in game, the Ender Dragon, the sound pitch, a protected drop spawned as loot, and
the Engine-blocked rows (the cosmic shader on inventory, hand and worn items; distinct Heaven Arrow entities).

# 1.100.0-alpha.2

Unreleased: no release is published; the manifests have moved on to `1.100.0-alpha.3` (above), and what follows is what alpha.2 held.
Targets Sunrise Dev `dev-2026-12-02-814d486`. Parity is 67% (133 of 199 rows Same, 20 Differs, 39 Untested, 3 Missing,
4 Engine-blocked; see `PARITY.md`).

In game, all four suites at commit `36157ce` on `814d486` (`9ad623e`, the merge that carries them, has the same
`src/`, `data/`, `assets/` and `tools/`), 0 failed and 0 skipped:

| Suite | Checks | Log |
|---|---|---|
| `tests/ingame.sh` (alpha.1 content) | 202 | `tests/results/ingame-36157ce.log` |
| `tests/ingame-next.sh` (machines, gear, entities, rendering) | 95 | `tests/results/ingame-next-36157ce.log` |
| `tests/ingame-coverage.sh` (blocks, resources, singularities, options, languages, advancements) | 241 | `tests/results/ingame-coverage-36157ce.log` |
| `tests/ingame-round2.sh` (round-2 features, JEI, a dedicated server with two clients) | 86 | `tests/results/ingame-round2-36157ce.log` |

Screenshots are in `tests/results/screens/` and `tests/results/screens/round2/`; the evidence notes of each lane are
`tests/results/PARITY-evidence-*.md`. 126 unit tests pass (`cargo test`).

What alpha.2 adds:

- Machines: the Neutron Collector (a pile every 7111 ticks, hopper output), the Neutronium Compressor (accumulating
  input, one material at a time, progress saved, hopper feed on top, Java's shift-click routing), the Matter Cluster
  Decompressor (a stack at a time, hopper output; breaking it drops its input and its output wrapped back into
  clusters), Matter Cluster merging on pickup (up to 16384), their menus and screens, and the `costModifier` and
  `costMultiplier` options (`[balance]`). The Compressed and Double Compressed Crafting Tables open a 3x3 crafting menu.
- Matter Cluster: right-click spills the contents in normal stacks (a super-critical cluster is left alone), the
  counter and shift-held contents tooltip, the `.full` and `.veryfull` names, and the full-cluster icon.
- Infinity tools: the World Breaker's hammer mode, area break (16x15x16 from a side face, 16^3 from the top or
  bottom), cluster-packed drops, knockback and bedrock breaking; the Planet Eater's destroyer mode; Nature's Ruin's
  felling and clearing; the Sword of the Cosmos (execution through totems, creative players and the creative-kill
  advancement, a player in full Infinity takes 4, blocking, five death messages, the rainbow Infinity damage line in its
  tooltip); the Longbow of the Heavens (13-tick rapid fire, no arrows needed); the Skullfire Sword's wither skulls and
  its `skeletonTypes` option. The weapons' attack damage is 1.7's.
- Infinity armour: full-set immunity and death immunity, night vision, water breathing and feeding, extinguishing,
  the breastplate's flight and its removal of every harmful effect by registered category, the boots' speed, jump boost
  and step height.
- Entities: the Endest Pearl and Gaping Void (with its fullscreen fade and orbit particles), heaven-arrow rain,
  immortal item drops.
- Rendering: the `universium` shader on dropped cosmic items (ported from GTNHLib, LGPL-3.0; `LICENSE-LGPL-3.0`),
  animated cosmic overlays on items and armour, halo and pulse, two-tint singularities drawn over their halo, rainbow
  and SANIC text, the Infinity armour model with wings (other players' wings from a synced list of flying players by
  entity id), and the bow's pull frames.
- Recipe panel: NEI's extreme and compressor handlers as categories of the built-in JEI 26.3.0 (Xtreme Crafting,
  Xtreme Shapeless, Neutronium Compressor), with the Dire Crafting Table and the compressor as workstations and click
  areas on their screens. JEI is off by default at this pin; switch it on to see them.
- The W guide: an English GuideME guide (`assets/avaritia/ae2guide/`, 20 pages and a scene, written by
  `tools/make_guide.py`; the optional `guideme` dependency in `sunrise-mod.toml`, no Rust link). W over an Avaritia item
  opens its page, `/guideme avaritia` the start page. A port addition, not a parity row; its drawing in game is not
  checked.
- Fractured Ores (`fractured = false` by default): the item with a per-ore tint, drops from Ancient Debris and any
  modded `#c:ores` block that drops itself, smelting and blasting recipes, off the creative tab.
- Protection: area breaks, felling, the grass swap, the bedrock breaker and the Gaping Void's destruction honour other
  mods' break vetoes and, on a dedicated server, vanilla spawn protection (read from the server's own
  `server.properties` and `ops.json`, since the engine has no ask for a connected player).
- Options: `boringFood` (the plain stew and meatballs), `skeletonTypes`, `fractured`, the PneumaticCraft, Metallurgy
  and DarkSteel catalyst switches, and the blocks' explosion resistance (2000 is 1200, as obsidian).
- Four in-game suites (above), with screenshots, and `tools/parity_counts.py`, which counts `PARITY.md` by status.
- `docs/engine-checks.md` and `docs/issues/`: what the pinned engine can and cannot do, and draft engine issues
  (render pipeline for items, spawn protection ask, release of a server-started use).
- `tools/make_cosmic.py` (the cosmic overlay frames; `--check` is a gate) and 126 unit tests.

Differs from the original on purpose (see `PARITY.md` for each): the compressor's cost base is 1, not GTNH's 0, with a
floor of 1; the cluster opener puts out one stack at a time and every side drains its output; a shift-click whose
result does not wholly fit crafts nothing; 26.3's iron-block sounds stand for 1.7's metal; the Longbow treats a use as
let go 8 ticks after the last use click (the engine sends no release for a use the server began; the sword uses the
game's own use since `ed6acea` and has no workaround); heaven arrows are vanilla arrows carrying a tag, and the Longbow
does not apply Punch; the area breaks, the felling, the grass swap and the Gaping Void honour other mods' break vetoes
and spawn protection; felling is bounded (256 blocks per level per tick, 35 blocks from the origin, 4096 queued);
immortal items are resisted against fire and lava only; the Gaping Void's core is an atlas approximation; Fractured
Ores are registered unconditionally, kept off the creative tab, tinted by a tint source and fractured only for drops
equal to their block; the recipe panel reads costs and optional catalyst entries from the client's config, cycles
inputs once a second and shows several cards per page; advancements also fire on a given catalyst.

Corrections to the earlier rows: the hammer's area is not 7x7 (range 8 gives 16x15x16 from a side face, 16^3 from the
top or bottom); the boots' jump boost does not depend on `fast`; Java's `stepUp` does not turn the step assist off.

Fixed from review and from the in-game runs (one commit each):

- A pickup merge vetoes the pickup, so the captured stack is not inserted a second time.
- Break vetoes are asked before the axe's grass swap and for each block of the Gaping Void's destruction.
- The Cluster Opener skips kinds that no longer exist, uses each stack's own limit and writes both slots atomically.
- The Compressor takes room from the output stack's own limit, and writes its slots and progress atomically.
- The axe's felling has a per-tick block budget, a reach and a visit cap, so a log/leaf checkerboard cannot run on
  without end.
- Skullfire Sword: it never dropped a wither skull; the killer is the blow's causing entity (`3d0caad`).
- Longbow of the Heavens: it kept firing after the use button was let go (`0e6e497`). Sword of the Cosmos: it stayed
  blocking after a click (`8d9105c`), now the game's own use (`ed6acea`).
- Infinity wings: they never rendered on the local player (`93dd6c6`), nor on other players (`15a7b37`).
- Blocks: the blast-proof ones had explosion resistance 400, not 1200 (`a94537b`); the Compressed Crafting Tables
  opened nothing (`183dc43`).
- `boringFood` did nothing (`d4967a1`); the weapons kept their templates' attack damage (`4ca0034`).
- Singularities drew darkened over their halo in slots (`13d4266`).
- A world with `fractured = true` would not load (`d762f93`); the Gaping Void's fade and orbit particles never drew
  (`528f793`); another player hit with the sword took only its base damage on a dedicated server (`a92ef40`).

Not yet (the Missing, Untested and Engine-blocked rows of `PARITY.md`):

- Not portable, so Missing: Thaumcraft, Botania and GregTech compatibility, the other compatibility switches, and AE2
  fluid drops from the opener.
- Untested: the three machine screens' drawing, the collector's and decompressor's menus, breaking the collector or
  compressor with contents, the helmet, pants and boots, death immunity, hammer knockback, the bedrock breaker and
  the clearing sneak-use, `endestTileGriefing`, the heaven arrows' save and cleanup rules, the sword on bosses, the
  halo and pulse, the armour model, the bow's pull frames, the cosmic shader on dropped items, and the recipe panel's
  reaction to a changed option.
- Engine-blocked at this pin: the cosmic shader on inventory, hand and worn items (animated overlay sprites stand in),
  and distinct Heaven Arrow entities and renderer (vanilla arrows carry a tag).

# 1.100.0-alpha.1

Unreleased. Targets Sunrise Dev `dev-2026-12-02-814d486`. Parity is 23% (27 of 116 rows Same, 1 Differs, 42 Untested,
43 Missing, 3 Engine-blocked; see `PARITY.md`).

In game: `tests/ingame.sh` drives the game through `sunrise-ctl`, and its 201 checks pass at commit `3c3d96c` on
`814d486` (`tests/results/ingame-3c3d96c.log`). It covers the textures, the nine blocks placed and persisting, all 36
items given, the Dire Crafting Table (all 19 extreme recipes, the grid rules, saving) and the `endStone` and `copper`
options. The rest is Untested or Missing in `PARITY.md`.

What exists:

- The nine blocks, ten resources, twelve singularities, Ultimate Stew, Cosmic Meatballs, Endest Pearl, Matter
  Cluster, five Infinity tools, Skullfire Sword and four Infinity armour pieces, registered with the original's
  textures and its English, German, Russian and Chinese language files. `tools/make_content.py` writes `assets/` and
  `data/` from `orig/`; `MAPPING.md` lists the 1.7.10 ids.
- The vanilla-grid recipes, nineteen 9×9 extreme recipes (`avaritia:extreme_shaped` and
  `avaritia:extreme_shapeless`), eleven compressor recipes (`avaritia:compressor`), the `c:` tags the materials use,
  loot tables and seven advancements, all as data.
- The Dire Crafting Table: block entity, 82-slot menu and screen, with the 9×9 shaped and shapeless matching in
  `src/crafting.rs`, and the original's grid rules:
  - two of one damageable item alone in the grid repair into one (durability left in each plus 5%);
  - taking the result uses one of each cell, and a container (a bucket, a bottle) goes to the inventory as in 1.7, not
    into its cell as 26.3's own table does; if the inventory is full it stays in its emptied cell;
  - shift-click on the result crafts again while the result fits, merging into the inventory from its right end, and
    gives no free craft; a shift-click whose result does not wholly fit crafts nothing (1.7 lost the overflow, so this
    one is `Differs` in `PARITY.md`);
  - shift-click on a grid cell or in the player inventory moves the stack as `transferStackInSlot` did;
  - breaking the table drops the grid but not the result, and the grid is saved with the world.
- Machine blocks that face the player who placed them. Their work is not written.
- The resources' tooltips.
- `config/avaritia.toml` with the Java options; the recipe options (`craftingOnly`, `endStone`, the material
  switches) choose which recipes load.
- Twenty-three unit tests (`cargo test`): the 9×9 matching, the extreme recipe format, the repair, remainder and
  shift-click logic, the menu's slot ranges, the screen's slot layout, the machines' facing, the options file and the
  tooltip table.
- `tests/ingame.sh`: the in-game suite above (201 checks pass). It launches the game twice, the second time with
  `copper = false` and `endStone = false`; see the script's header for usage.
- `PARITY.md`: 116 rows, of which 27 are Same (unit tests or the in-game run).

Fixed since the first alpha.1 build:

- Textures: the `.mcmeta` files are now strict JSON, so every `avaritia:` texture loads (no missing-texture sprites).
- The Dire Crafting Table keeps its compiled recipes while the loaded recipes are the same. It had recompiled all 18 on every slot change (re-resolving every ingredient and logging a line per empty tag).

Not yet:

- The Neutron Collector, Neutronium Compressor and Matter Cluster Decompressor do nothing; singularities cannot be
  made.
- The Infinity tools' and armour's behaviour, the Gaping Void, Heaven Arrows and Immortal Item.
- The cosmic shader and the other rendering (the shader on GUI and hand items is Engine-blocked at this pin; see
  `docs/engine-checks.md`); recipe-panel categories; the W guide.
- Survival-mode checks (mining, drops), the Compressed and Double Compressed Crafting Tables as 3x3 stations, and the
  options `craftingOnly`, `boringFood` and six of the seven material switches, in game.
