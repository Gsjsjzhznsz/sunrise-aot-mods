# Blood Magic for Sunrise

Blood Magic: Alchemical Wizardry is a native mod for **Sunrise Dev `814d486`** (Minecraft Java 26.3). This is the first public alpha, version `3.3.8-alpha.1`.

![A Blank Slate floating above the red basin of a filled Blood Altar](page/blood-altar.png)

*Captured during alpha testing on Sunrise Dev `814d486`.*

The alpha includes the Blood Altar, Soul Network, sigils, alchemy, demon will, rituals, item routing, and Living Armour. The in-game guide is available with the optional GuideME library.

The bloodstone comparator stayed unpowered in testing. In a scene with 18 ticking Blood Magic blocks, the two paired runs averaged about **0.104 ms** added client CPU time per frame and **0.160 ms** added block-entity time per server tick. See the [alpha notes](CHANGELOG.md) for measured results and feature gaps.

[Gallery](https://joeypc6.github.io/BloodMagic-Sunrise/) ? [Credits and changes](NOTICE) ? [CC BY 4.0](LICENSE)

## Development reference

The milestone notes below describe the implementation history.

## Layout

- `src/altar.rs`: BloodAltar (state, update, updateAltar, startCycle, checkTier, sacrificialDaggerCall, fill and
  drain, getAnalogSignalStrength), with its world behind `AltarWorld`; unit-tested.
- `src/tiers.rs`: AltarTier's components (all six tiers), ComponentType, BloodRuneType, the rune blocks,
  AltarUtil.getTier / getUpgrades / getFirstMissingComponent; unit-tested.
- `src/altar_block.rs`: BlockAltar and TileAltar in the world (tick, right clicks, comparator, redstone pulse), the
  altar recipes, the structure scan, PlayerSacrificeHelper.findAndFillAltar.
- `src/network.rs`: SoulNetwork, SoulTicket, BMWorldSavedData; unit-tested.
- `src/orbs.rs`: the five orbs, ItemBloodOrb, IngredientBloodOrb, Binding / BindableHelper and
  GenericHandler.onInteract.
- `src/dagger.rs`: ItemSacrificialDagger. `src/sigils.rs`: Divination, Water, Lava, Void and Green Grove.
- `src/array.rs` (milestone 2): ItemArcaneAshes, BlockAlchemyArray and TileAlchemyArray, the crafting effect, the
  `bloodmagic:array` recipes and the circle (RenderAlchemyArray); the array's logic is unit-tested.
- `src/ritual.rs` (milestone 3): ritual stones, inscription tools, activation crystals, the Master Ritual Stone, the
  ritual framework and the first rituals; shapes, turning, matching, areas, the saved state and redstone are
  unit-tested.
- `src/incense.rs` (milestone 2): the Incense Altar, the path blocks, tranquility, the player's incense and the
  held sacrifice; the rings, the bonus tables and the sacrifice maths are unit-tested.
- `src/table.rs` (milestone 2): the Alchemy Table (BlockAlchemyTable, ItemBlockAlchemyTable, TileAlchemyTable,
  ContainerAlchemyTable, ScreenAlchemyTable, RecipeAlchemyTable); its state, matching and tick are unit-tested.
- `assets/`, `data/`: written from the Java mod's resources by `tools/make_fork_content.py` (argument: the
  BloodMagic 1.20.1 checkout, default `Z:/AE2Converter-build/tmp/bloodmagic-java/src`). Run it after changing it.

## What milestone 1 has

- **Content**: the Blood Altar; the blank rune and the nine rune types in both strengths (19 blocks); the large
  bloodstone brick and bloodstone brick; the five blood orbs; the Sacrificial Knife; the five slates; the weak blood
  shard; the Divination, Water, Lava, Void and Green Grove sigils; life essence (fluid, block, bucket). Their models
  (the altar's OBJ model through `neoforge:obj`), textures, loot tables, mining tags, English names, the
  `bloodmagic:sacrifice` damage type and its tags, and every crafting and altar recipe whose ingredients are ported
  (24 of them, with IngredientBloodOrb's `bloodmagic:bloodorb` ingredient).
- **Blood Altar**: tiers one to six from the structure (tier five needs the hellforged blocks of a later milestone),
  rune upgrades (speed, sacrifice, self-sacrifice, displacement, capacity, augmented capacity, orb, acceleration,
  charging; the `2` runes count twice), crafting with progress, drain and the 30-tick cooldown, the input and output
  buffers and their transfer, charging, filling a bound orb's network, one slot (right click in and out, hoppers),
  the comparator (blood level, or the orb's network over bloodstone) and the redstone pulse over a lamp.
- **Sacrificial Knife**: 1 heart for 200 LP into the nearest altar (2 blocks around), self-sacrifice runes applied;
  sneaking in creative fills the altar.
- **Soul Network**: per player, in the world (an attachment on the overworld), so altars fill it while the player
  is offline; add / syphon / syphonAndDamage (health pays what the network can't, with Java's hit count), the orb tier.
- **Orbs and binding**: an orb or sigil binds to the first player to right-click with it (name kept up to date); an
  orb gives 200 LP for 3 hits of sacrifice damage; orbs stay in the crafting grid; tooltips.
- **Sigils**: Divination (the altar's tier, blood and capacity, or the bound network's LP), Water and Lava (fill a
  block entity's tank, waterlog, place a source; water hisses away where it evaporates), Void (takes a fluid source or
  a waterlogged block's water), Green Grove (sneak-use toggles; bone meal on use; while active, plants grow around the
  player and 150 LP is drawn every 5 seconds), with the toggled model.

## Milestone 2 so far

- **Arcane Ashes and the alchemy array**: the ashes (20 uses) draw an array on the face clicked, turned the way the
  player looks; a right click puts the base input in, a second the added input, and a matching recipe crafts for
  200 ticks, then drops its output at the middle and the array is gone (its other items scatter). The circle is
  drawn as Java draws it: rising, spinning, tilting and shrinking away, with the recipe's own circle (or the base
  array's). The five sigil recipes are ported (Divination: redstone on a blank slate; Water, Lava, Void and Green
  Grove: their reagent on a blank or reinforced slate), with the four reagents as items.

- **The Alchemy Table**: crafted from stone, planks, iron, gold and a blank slate; it stands two blocks long (the
  second half invisible) and breaks as one. Six inputs, a blood orb and the output: a shapeless recipe runs for
  its ticks once the orb's tier and its owner's LP allow it, then takes the LP and uses up the inputs (buckets give
  their bucket back, the Water and Lava sigils stay). The screen is Java's: progress, the orb and LP warnings, and
  the side settings (pick an empty slot, then D U N S W E) that decide which faces hoppers and pipes reach each
  slot from, either half answering as the table. 20 recipes are ported, Arcane Ashes and the four reagents among
  them, so every sigil of the port can now be made in survival.

- **The altar's renderer** (RenderAltar): the blood in its basin, as high as it is full, and the item on it turning
  above it. The server sends the altar to the client where Java does (sendBlockUpdated: a cycle starting, the
  buffers moving, charging, a tier check) and whenever its item changes.

- **The altar's fluid capability** (VariableSizeFluidHandler): from every side, pipes and tanks see one tank with the
  altar's blood and capacity; life essence put in goes to the input buffer and what is taken out comes from the
  output buffer, which the altar fills and empties at its displacement runes' rate.

- **Incense**: the Incense Altar and the eight path blocks (wood, stone, worn stone and obsidian, brick and tile, path
  levels 2 to 8), with their recipes. Every 100 ticks the altar finds the square rings of path around it and adds up
  the tranquility of the blocks on and over them (Java's table: crops, farmland, leaves, logs, water, lava, fire,
  candles and the rest); players within five blocks gain incense up to what it gives. With incense, the Sacrificial
  Knife is held (its ceremonial look) and letting go gives the health down to a tenth of the maximum, at
  `100 * (1 + incense)` LP a health point, into the nearest altar.
- **The Dagger of Sacrifice** (an altar recipe): a mob it hits goes into the nearest altar, at Java's LP per health
  point (100 for farm animals and villagers, 15 slimes, 10 endermen, 25 the rest; half for a baby), and dies.

## Milestone 3 so far

- **Five more sigils**, made on the array from their reagents (now Alchemy Table recipes too): the Seer's Sigil
  (Divination's readings under its own name), Haste (Haste I while on), Magnetism (items and experience orbs within
  5 blocks come to the player), Frost (Frost Walker I: still water under the player's feet freezes) and Air (a fling
  along the look, the fall forgotten, 50 LP). Divination and Seer's also read an Incense Altar (its tranquility and
  bonus). The toggled ones (Green Grove, Haste, Magnetism, Frost) cost their upkeep every 5 seconds and turn off
  when the network can't pay it.

- **Rituals** (the framework and four rituals): blank ritual stones and the Master Ritual Stone (crafting recipes),
  the elemental stones made with the Air, Fire, Water, Earth and Dusk Inscription Tools (altar recipes, 40 uses),
  and the activation crystals (the weak one from a Lava Crystal in the altar). A bound crystal on the master stone
  starts the first ritual whose stones stand around it in any turn, if the crystal is strong enough and the owner's
  network pays the activation cost; it runs while its stones stay, paying its LP (nausea for the owner when the
  network can't), paused by redstone. Ported: the Ritual of the Full Spring (water above the stone), the Well of
  Suffering (mobs around hurt into the nearest altar), the Ritual of the Feathered Knife (players above 30% health
  bled into it) and the Ritual of the High Jump.
- **The Ritual Diviner**, plain and dusk (crafting recipes): sneak-use in the air picks the next ritual it can build
  (the plain one can't place dusk stones), use in the air turns it (north, east, south, west); used on a Master
  Ritual Stone it places the ritual's stones from the inventory, one every 4 ticks, inscribing stones of the wrong
  rune, until the ritual stands or something is in the way. Its tooltip names the ritual, and with Shift shows its
  turn and its stones by rune.
- **More rituals**: Zephyr (items into the chest above), Full Stomach
  (feeds players from the chest's food), Placer (blocks from the chest), Felling (logs and leaves cut into the chest
  as a diamond axe drops them), Magnetism (ores from below brought up; bigger with an iron, gold or diamond block
  under the stone), Regeneration (Regeneration I for the hurt), Speed (throws everything the way it faces), Green
  Grove (random growth ticks), Lava (lava above), Harvest (ripe crops, tall plants, pumpkins and melons, berries,
  nether wart, kelp and vines, replanted where Java replants), Ellipsoid (a shell built from the chest's blocks),
  Sphere (a ball of ground lifted out) and Animal Growth (baby animals grow faster; read and grown through their
  saved `Age`, as /data merge entity).
- **Demon will**: the five raw souls and the four tartaric gems (souls picked up go into the gems, a gem's use
  shares a tenth with the others), the Soul Snare (thrown; a snared mob drops raw will), and the Hellfire Forge
  (its menu, recipes `bloodmagic:soulforge`, the will it needs and drains, gems crafted keeping their will).
- **The will aura**: each chunk's will by type (a chunk attachment, Java's `base` and `current` keys). The Demon
  Crucible burns a gem's will into it (10 a tick, up to 100 a type) or, powered, fills the gem back, and burns
  crystals 50 at a time; the Hellfire Forge draws 1 of each type a tick into its gem.
- **Crystals**: the five crystal clusters grow from the chunk's will of their type (45 will a crystal; raw will at 90
  and 0.6 of the speed for the other types), up to 7, one every 5 seconds once a whole one is stored; a player
  carrying more than 512 will knocks one off by hand, and breaking drops a crystal per age. Cluster items place
  on the face clicked (or the nearest one that holds). The Demon Crystallizer grows a new cluster of the chunk's
  strongest will above it (99 will, 1000 ticks), the Demon Pylon pulls will from the chunks 16 blocks away.
- **The Teleposer**: three foci (ranges 0 to 2) and the Teleposition Sigil, linked by using them on a Teleposer. On a
  rising redstone signal two Teleposers swap the entities and blocks above them (block entities keep their data;
  players change dimension), paid in LP by the focus's owner. The sigil takes its user to its Teleposer (1000 LP).
- **The sentient tools**: the sword, axe, pickaxe, shovel and scythe (made in the Hellfire Forge). Each draws on the will its
  holder carries: the largest type's bracket (16 to 4000) sets its damage, attack speed, the will a hit drains and, for
  vengeful, movement speed; the digging tools dig faster. Corrosive withers, a steadfast kill gives absorption, and a
  monster killed with one drops will of its type into the player's gems. Models show the tool's type (and the
  sword's activation), as do the gems'. The scythe also strikes all around: everything near the mob it hits, and
  on each swing everything within 2 blocks of the point 2 blocks ahead.
- **The Sigil of Suppression**: while on (400 LP every 5 seconds), the liquid blocks within 5.5 blocks of its holder
  become spectral blocks that keep the liquid and give it back 200 ticks after the sigil leaves (100 solid, 100
  leaking).
- **The Sigil of Holding**: carries five sigils and acts as the selected one (when bound), each ticking as if
  carried. Open Sigil of Holding (a key, unbound as in Java) opens its five-slot menu; sneak-scrolling or the two
  cycle keys pick the next or previous sigil there.
- **Living Armour**: the four pieces, made in the binding array (now ported: 300 ticks, a visual bolt every 50).
  Worn as a full set, the chestplate keeps its upgrades: what the player does trains them, under a 100-point cap.
  Health, speed, knockback resistance, fire and poison resistance, physical, arrow and fall protection,
  digging, self sacrifice, experienced, repair, sprint attack and melee damage training, crippled arm, quenched
  and battle hungry act; the downgrades' and
  diamond protection's and melee damage's attributes apply.
- **Item routing**: the routing, input, output and master nodes, linked with the Node Router (16 blocks at most).
  Each second the master moves up to 16 items (plus 16 per Master Core) from input faces to output faces through
  their standard filters, highest priority first; a speed core runs it a tick sooner each; redstone on a node or the
  master cuts it off. A node grows an arm toward each sturdy neighbour.
- **The will gauge**: carried, it shows the chunk's will by type in five bars at the top left (the amounts while
  sneaking), sent every 50 ticks.
- **The Ritual Tinkerer**: sneak-use changes its mode. On a Master Ritual Stone it tells what the ritual does (and
  what each will type adds), picks the range to change (then two corners clicked set it, within the ritual's limits;
  sneaking with an orb in the off hand resets every range), or takes the will types from the demon crystals on the
  hotbar.
- **Demon will in rituals**: a ritual draws only the types the Tinkerer set. The Full Spring and the Lava ritual
  fill a tank with raw will (lava costs less LP with it); Lava also gives Fire Fuse (vengeful) and Fire Resistance
  (steadfast), and destructive will widens its range. Speed: raw and corrosive go faster, destructive carries only
  children, vengeful only adults, steadfast gives Soft Fall. Regeneration: corrosive drains mobs to heal players.
  Green Grove: raw runs it faster, vengeful grows more, destructive widens it, steadfast wets the soil. Animal
  Growth: raw runs it faster, vengeful shortens breeding waits, steadfast breeds from the chest, destructive turns
  adults into Sacrificial Lambs (they hunt monsters and explode). Feathered Knife: raw runs it faster, steadfast
  and vengeful change the health it stops at, corrosive spends incense (Soul Fray after), destructive raises the LP.
- **The Blood Light**: the Sigil of the Blood Lamp lights the face looked at, or throws a light that lands as one
  (10 LP each, half a second apart); the light gives level 15 and red dust.

## Overnight 2026-11-28 (not yet tested in game)

- **The demon dungeon's blocks**: demon stone, bricks (three kinds), small bricks, tiles, polished stone, eyes
  (light 15), Hellforged (metal) blocks, pillars and pillar caps (set on the clicked face), and the stairs, walls,
  slabs and gates, each in the raw and the four will-type colours; the cracked bricks, the assorted bricks, the
  dungeon ore and the emitter (a redstone source, light 8). Their stonecutting, smelting and blasting recipes, Blood
  Magic's own tags and Forge's common tags (as `c:` tags).
- **The Alchemical Reaction Chamber**: nine slots (the tool from above, five outputs below, input and bucket slots
  on the sides), a 20-bucket input and output tank (pipes fill the input and drain the output; a held bucket works on
  it), its recipes at 0.005 a tick times the tool's speed with the extra outputs' chances, the furnace tools'
  smelting, and its screen (progress arrow, both tanks). The ARC tools (cutting fluids, explosive powder and cells,
  resonators, furnace and hydration cells, the Sanguine Reverter) with their uses and tooltips, and the ore chain's
  materials (sands, fragments, gravels, dusts, oils, parts, catalysts, filling agents).
- **Anointments**: the 56 flasks (tinted by kind) used with a tool or bow in the other hand; the holder shown on the
  tool (Shift for uses left); melee damage, holy water, silk touch, fortune, looting, smelting, voiding, hidden
  knowledge, repairing, quick draw, bow power and bow velocity, each wearing off with use.
- **Explosive charges**: shaped (normal, augmented, deep), deforester, vein-mine and fungal charges (two strengths
  each): placed on a face, a 5-second fuse, then the blast clears the shape or the mapped tree, vein or mushroom,
  dropping what a diamond pickaxe would.
- **Living Armour**: the upgrade tome (its upgrades onto the worn armour, one level a use or all while sneaking),
  the tome scraps' tooltip, gilded (gold given to piglins trains it; piglins stay neutral) and storm trooper (shots
  go astray).
- **The Weak and Strong Tau**: crops on farmland that prick what stands by them (weak tau may turn strong; strong
  tau grows only on a prick), no bone meal.
- **Eleven more rituals** (28 in all): Condor (flight around it), Crystal Harvest, Crystal Split, Forsaken Soul,
  Grounding, Yawning Void, Crushing, Geode, and the Living Armour rituals: Evolve (300 points), Upgrade Remove
  (upgrades out as tomes) and Downgrade (Penance: key items and points from tomes and scraps in the chest).
- **The effect arrays**: movement, updraft, spike, bounce, day and night (the clock moved to the next morning or
  night over 100 ticks).
- **The HUD**: an altar's tier and blood (Divination Sigil) or also its crafting, consumption and charge (Seer's
  Sigil), an Incense Altar's tranquility and bonus, and the Sigil of Holding's bar of five.
- **Alchemy flasks**: the flask (8 drinks), its splash and lingering forms, and their Alchemy Table recipes: add an
  effect, lengthen, strengthen, transform, refill, cycle and turn into a splash or lingering flask (the highest
  priority recipe wins, as Java's). Blood Magic's effects for them: Flight, Gravity, Heavy Heart, Grounded,
  Suspended, Passivity, Bounce, Obsidian Cloak, the Hard Cloak and Spectral Sight (living things outlined nearby).
- **The Tome of Peritia**: stores experience (use to take a level's worth back, sneak-use to put a level in).
- **The W guide** (with GuideME): Blood Magic's book as short pages, recipes and scenes, 184 pages.

## Not done yet

- The binding array is drawn as one circle (Java's five sweeping ones aren't).
- Living Armour's elytra glide and jump bonuses, the trainer and the tome-combining recipe.
- GuiEditHUD (moving the HUD's elements).
- Tau's tranquility value; the config file's sacrificialValues (Java's defaults are compiled in).
- The dungeon, meteor, crafting and living-armour rituals, the imperfect rituals, the diviner's hologram and the
  dawn diviner, the Dawn inscription tool and the Lava Crystal as a fuel. In the will rituals: Green Grove's seed
  planting (steadfast) and Plant Leech (corrosive), and the Tinkerer's range hologram.
- Demon will's other users: sentient armour, the Demon Crystallizer's catalysts and the demon-will mobs.
- The Holding sigil's model showing the selected sigil.
- Routing: the composite filter and the beams between linked nodes.
- Anointed charges (the Hellfire Forge's charges with anointments) and the will-power anointment's effect.
- Plant Leech. Every other system: dungeons, meteors, Spectral Sight, JEI and Jade compat, commands
  (`/bloodmagic network ...`), the config file (the defaults are compiled in: sacrificialDaggerConversion 100,
  sigil costs 100 / 1000 / 50 / 150), the advancements.
- The sigils' holding-sigil path (ISigil.Holding) and fake-player rules beyond "fake players can't use them".

## Workarounds kept, and why

- **Silk touch (anointment) drops the block's own item**: Java rerolls the block's loot table with a silk-touched
  tool, which a few tables answer with something else; no hook here rolls a table with another tool after the break.
- **The ARC's bucket slots know water, lava and life essence buckets**; a held fluid container goes through
  FluidUtil's port and works for any fluid. Its screen draws those three fluids and shows only the amount of others.
- **A charge's anointments**: the Hellfire Forge's anointed charges aren't made, so a placed charge carries none.
- **Flasks keep their effects by id** (`effectholder`'s `Id` as a string; Java's numeric registry id), and a thrown
  flask is the game's splash or lingering potion of its effects (Java's EntityPotionFlask splashes the same way).
- **Grounded and Suspended are attributes** (jump strength and gravity at zero) where Java zeroes the jump's motion and
  sets noGravity; a bounce is given on the tick after the landing, from the speed of the tick before.
- **Anointment uses spent on a hit are taken on the attacker's next tick** (the damage hooks can't edit the weapon).

- **A cluster's growth counter is the level's time**: Java's tick counter isn't saved (it restarts at 0 on load);
  the level's time gives the same every-second and every-five-seconds steps.
- **The Teleposer copies Java's quirks**: the entities at the far end are looked for in the Teleposer's own level,
  and only players change dimension. A swapped block's scheduled tick isn't carried over (no API to ask for it).
- **Sentient tools**: looting is read from the weapon's own `minecraft:enchantments` (other mods' changes to the
  level, which Java's LootingLevelEvent sees, are missed); the dig speed is added on the server only (the client
  predicts the template's and is corrected); the template's wear is kept (Java's axe wears 1 a hit, not 2); an
  "enemy" is a mob of the monster category.
- **The scythe's sweep**: Java's copy of Player.attack is kept (sprint knockback, critical hits that compound over
  the targets of one strike, the sounds, 0.1 exhaustion); enchantment damage, knockback and fire aspect aren't
  added (no API to read them there), only living things are struck, and the wear on a hit is the hoe's.
- **The will gauge's aura travels in a synced player attachment** (`bloodmagic:aura_view`) instead of a packet; the
  50 ticks follow the level's time, and the element sits at Java's default place (no HUD editor).
- **The ritual effects tick in the entity's tick**: Sunrise's effect tick may only heal, hurt and feed, so Soft
  Fall, Fire Fuse and the Sacrificial Lamb act from `entity_tick_post` for the entities given one. The lamb hunts
  the vanilla monsters by id (Java: anything of the Monster class). Breeding food is the species' vanilla
  `<species>_food` tag. A ritual's will-set refresh time is saved in its tag (`refreshTime`), where Java keeps it
  unsaved.
- **Living Armour's heal, jump and hit experience waits a tick**: those hooks can't edit the chestplate, so their
  experience is applied on the player's next tick and their effects use the stats as of that tick; the
  chestplate's last durability point isn't checked. Java's sprint-attack bonus is never added in Java either
  (getAdditionalDamage skips upgrades without an armour provider).
- **Routing menus are simpler**: a node's menu shows its six faces' filter slots in a row (Java shows the selected
  face's and side buttons), with no priority buttons yet; the filter's ghost slots set and clear by click, any
  amount. The master's connection map (never read in Java) isn't kept, and only a node broken by a player leaves
  its network (Java's onRemove also covers other removals).
- **The Holding sigil runs its sigils over an owned copy**: there is no place for a stack inside another item, so
  while the selected sigil acts, the hand and place lookups answer its copy (`orbs::with_inner`) and it is saved
  back after. Its model is the plain sigil (Java's custom loader draws the selected one over it).
- **The spectral block counts its own stages**: Java schedules two block ticks, which no item hook can ask for here
  (sunrise#6215), so its block entity counts them, a refreshed block starts its solid stage anew, and the liquid is
  kept as its block id and `level`.
- **The thrown Blood Light is a snowball underneath**: it is gone after any hit, where Java's flies on through what
  it can't light; nor is there BlockProtectionHelper's place event for other mods to refuse.

- **Felling and Harvest play the block's sound without its break particles**: the server's particle send takes a
  sprite, not a block state, and level event 2001 needs a global state id no API gives. **Magnetism and Sphere move
  blocks by state** (Utils.swapLocations also moved block entities).

- **Only the ported rituals compete for a set of stones**: Java picks the first ritual by id whose stones stand among
  all 32, so a layout that also holds an unported ritual's stones may start a different ritual here than there.


- **The player's incense is a player attachment** (`bloodmagic:incense`, Java's `BM:CurrentIncense` and
  `BM:MaxIncenseFromLastAltar` keys), where Java used the player's persistent data. A baby mob is sacrificed only if
  it is one of the vanilla `Enemy` mobs that can be babies (zombies, husks, drowned, zombie villagers, zombified
  piglins, piglins, hoglins, zoglins): no API reads `instanceof Enemy` yet (sunrise#4751). `SimpleWaterloggedBlock` is read as "has a
  `waterlogged` property set and a source fluid".

- **The altar's item reaches the client in its tag** (`renderItem`): a client's copy of a block entity has no item
  slots, so the server keeps a copy of the slot there for RenderAltar.

- **The Alchemy Table's halves go together**: when one half goes, the other turns to air (`update_shape`), and only
  the visible half drops the item. Java removed the visible half's partner only through comparator updates, so
  breaking the invisible half could leave a lone table. Its progress, warnings and side settings reach the screen
  as the menu's data slots (Java synced the tile and sent a packet for the warnings). Shift-clicking an orb from
  the inventory takes the game's default route (the first input slot that takes it), not Java's (the orb slot).
  Unbreaking isn't applied to a tool used as an input. The potion flask and filter-merge recipes wait for their
  items.

- **The array's circle is named in its tag** (`texture`, a block-atlas sprite) by the server: Java's client finds it
  from the recipes, which a 26.3 client doesn't get. The server sends it, with the counter, when the array is used
  or its slots change; between updates the client counts the ticks itself, as Java's client copy of the tile does.

- **The networks are kept in an overworld attachment** (`bloodmagic:soul_networks`, BMWorldSavedData's compound),
  read when the overworld first ticks and written back after a change. Sunrise has no world SavedData for mods; a
  level attachment is per dimension, and `Holder::Level` is the level in place, so the overworld's tick is where it
  is read and written. The networks themselves are in memory between (`network::NETWORKS`), as Java's dataHandler.
- **Life essence's ids**: a Sunrise fluid's block takes the fluid's id (`bloodmagic:life_essence_fluid`; Java's was
  `life_essence_block`), its bucket is `bloodmagic:life_essence_fluid_bucket` (Java: `life_essence_bucket`) and its
  flowing form `bloodmagic:flowing_life_essence_fluid` (Java: `life_essence_fluid_flowing`). Sunrise #5181 (in the
  ba1f24e pin) lets a fluid file name its `bucket_item` and `world.flowing`, but the local mod tool (2026-11-23)
  still refuses those fields; switch to the Java ids once a newer tool is in use. The block's own id (`world.block`,
  sunrise#6118, rollup 241) is ready behind `BM_FLUID_BLOCK_ID=1` for the generator, off until the base has it.
- **The altar's comparator value and redstone pulse are worked out in the altar's tick** and read by the block
  parts (`analog_output` and `block_signal` get a read-only level and must not read the world). The running recipe
  is kept in memory, as BloodAltar.recipe is (not saved).
- **Green Grove grows through `LevelRef::bone_meal`**, which is BoneMealItem.growCrop: it checks isBonemealSuccess
  (a sapling grows 45% of the times it is picked; Java's passive growth calls performBonemeal directly, every time)
  and posts level event 1505 (growth particles and the bone meal sound), where Java posts 2005 (particles only; 26.3
  has no 2005). No API calls performBonemeal on its own.
- **Divination's chat lines are plain `tell`s**; ChatUtil.sendNoSpam also deleted its previous lines.
- **Level.mayInteract** is checked against the world border only: spawn protection is not readable from a mod.
- **Water and lava sigils into tanks** only reach blocks with a block entity, as Forge 1.20.1's
  FluidUtil.getFluidHandler did (Sunrise's `FLUIDS` also answers for cauldrons).

## Checks

`cargo sunrise-mod check`, `cargo test` (the altar maths, tiers, network, orbs) and `cargo clippy`, with the
environment of the other ports (`sunrise-env.sh`, `SUNRISE_MOD_CACHE`, `CARGO_TARGET_DIR` on Z:) and the shared build
lock. Not run in game yet.
