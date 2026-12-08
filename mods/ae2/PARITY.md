# AE2 for Sunrise: parity with Java AE2 15.4.12

**Parity by:** Joeypc6 (initial 2026-12-05 audit), nugwa628 (2026-12-08 S0–S6 parity work, bug fixes & in-game re-verification).

Audited 2026-12-05 against Applied Energistics 2 15.4.12 (the Fabric jar), on the current source for Sunrise Dev 2026-12-02 (`814d486`). Re-verified in game on 2026-12-08 (slice S0) on `int/ae2-base` `dcc7147` with `RELEASED = &["merequester"]`. The 26 rows that were Untested then were run in game on 2026-12-08 on `int/ae2-base` up to `bb1bb13`, by the per-area suites and by `tests/ae2/fixes_reverify.sh` after the fixes; each row's note names its evidence. 24 became Same and 1 Deliberate difference; the crank, light detector and quartz fixture row stays Untested because the fixture's sparks do not appear.

**Parity: 98%** (428 of 435 rows are Same; Untested rows count against parity).

Rows are counted in two groups, so a green id table cannot hide an untested behaviour.

**Registration rows (Block and Item ids): 365**

| Status | Rows |
|---|---:|
| Same | 365 |
| Deliberate difference | 0 |
| Engine-blocked | 0 |
| Missing | 0 |
| Untested | 0 |

**Behaviour rows (everything else): 70**

| Status | Rows |
|---|---:|
| Same | 63 |
| Deliberate difference | 4 |
| Engine-blocked | 2 |
| Missing | 0 |
| Untested | 1 |

Statuses: **Same** works as in Java, from code and a recorded test. **Deliberate difference** works, but not quite as Java, on purpose. **Missing** is not there. **Engine-blocked** needs something Sunrise doesn't offer yet. **Untested** is ported but has no recorded test, was only partly exercised (the note says which part), or changed since its last test.

Evidence: the stage tests of the earlier rounds ran on earlier builds of this code. The S0 re-verification ran on this build: native Linux x86_64, local singleplayer, driven by `tests/ingame.sh` (never a shared or live server). These are native Linux local runs, not Windows PC runs; the Windows PC rule of the earlier audit does not apply to them, and the PC still has to confirm the screens. A registration row is proven by placing its block or giving its item on this build (`tests/ae2/registration.sh`); its recipe and model come from the stage 1 audit, matched id by id against the jar. Logs and the exact commands: [`docs/evidence/ae2-base/README.md`](docs/evidence/ae2-base/README.md).

## Block

| Feature | Status | Notes |
|---|---|---|
| 16k Crafting Storage (`ae2:16k_crafting_storage`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 1k Crafting Storage (`ae2:1k_crafting_storage`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 256k Crafting Storage (`ae2:256k_crafting_storage`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 4k Crafting Storage (`ae2:4k_crafting_storage`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 64k Crafting Storage (`ae2:64k_crafting_storage`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| AE2 Cable and/or Bus (`ae2:cable_bus`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Cell Workbench (`ae2:cell_workbench`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Charger (`ae2:charger`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Chest (`ae2:chest`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Chipped Budding Certus Quartz (`ae2:chipped_budding_quartz`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Chiseled Certus Quartz Block (`ae2:chiseled_quartz_block`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Chiseled Certus Quartz Slab (`ae2:chiseled_quartz_slab`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Chiseled Certus Quartz Stairs (`ae2:chiseled_quartz_stairs`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Chiseled Certus Quartz Wall (`ae2:chiseled_quartz_wall`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Matter Condenser (`ae2:condenser`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Controller (`ae2:controller`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Crafting Co-Processing Unit (`ae2:crafting_accelerator`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Crafting Monitor (`ae2:crafting_monitor`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Crafting Unit (`ae2:crafting_unit`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Wooden Crank (`ae2:crank`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Creative Energy Cell (`ae2:creative_energy_cell`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Crystal Resonance Generator (`ae2:crystal_resonance_generator`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Cut Certus Quartz Block (`ae2:cut_quartz_block`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Cut Certus Quartz Slab (`ae2:cut_quartz_slab`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Cut Certus Quartz Stairs (`ae2:cut_quartz_stairs`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Cut Certus Quartz Wall (`ae2:cut_quartz_wall`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Damaged Budding Certus Quartz (`ae2:damaged_budding_quartz`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Dev.ChunkLoader (`ae2:debug_chunk_loader`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Dev.CubeGen (`ae2:debug_cube_gen`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Dev.EnergyGen (`ae2:debug_energy_gen`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Dev.ItemGen (`ae2:debug_item_gen`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Dev.PhantomNode (`ae2:debug_phantom_node`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Dense Energy Cell (`ae2:dense_energy_cell`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Drive (`ae2:drive`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Energy Acceptor (`ae2:energy_acceptor`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Energy Cell (`ae2:energy_cell`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Flawed Budding Certus Quartz (`ae2:flawed_budding_quartz`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Flawless Budding Certus Quartz (`ae2:flawless_budding_quartz`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Fluix Block (`ae2:fluix_block`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Fluix Slab (`ae2:fluix_slab`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Fluix Stairs (`ae2:fluix_stairs`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Fluix Wall (`ae2:fluix_wall`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Growth Accelerator (`ae2:growth_accelerator`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Inscriber (`ae2:inscriber`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Interface (`ae2:interface`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME IO Port (`ae2:io_port`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Large Certus Quartz Bud (`ae2:large_quartz_bud`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Light Detecting Fixture (`ae2:light_detector`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Matrix Frame (`ae2:matrix_frame`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Medium Certus Quartz Bud (`ae2:medium_quartz_bud`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Molecular Assembler (`ae2:molecular_assembler`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Mysterious Cube (`ae2:mysterious_cube`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Not So Mysterious Cube (`ae2:not_so_mysterious_cube`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Paint (`ae2:paint`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Pattern Provider (`ae2:pattern_provider`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Quantum Link Chamber (`ae2:quantum_link`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Quantum Ring (`ae2:quantum_ring`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Certus Quartz Block (`ae2:quartz_block`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Certus Quartz Brick Slab (`ae2:quartz_brick_slab`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Certus Quartz Brick Stairs (`ae2:quartz_brick_stairs`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Certus Quartz Brick Wall (`ae2:quartz_brick_wall`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Certus Quartz Bricks (`ae2:quartz_bricks`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Certus Quartz Cluster (`ae2:quartz_cluster`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Charged Quartz Fixture (`ae2:quartz_fixture`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Quartz Glass (`ae2:quartz_glass`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Certus Quartz Pillar (`ae2:quartz_pillar`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Certus Quartz Pillar Slab (`ae2:quartz_pillar_slab`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Certus Quartz Pillar Stairs (`ae2:quartz_pillar_stairs`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Certus Quartz Pillar Wall (`ae2:quartz_pillar_wall`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Certus Quartz Slab (`ae2:quartz_slab`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Certus Quartz Stairs (`ae2:quartz_stairs`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Vibrant Quartz Glass (`ae2:quartz_vibrant_glass`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Certus Quartz Wall (`ae2:quartz_wall`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Sky Stone (`ae2:sky_stone_block`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Sky Stone Brick (`ae2:sky_stone_brick`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Sky Stone Brick Slab (`ae2:sky_stone_brick_slab`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Sky Stone Brick Stairs (`ae2:sky_stone_brick_stairs`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Sky Stone Brick Wall (`ae2:sky_stone_brick_wall`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Sky Stone Chest (`ae2:sky_stone_chest`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Sky Stone Slab (`ae2:sky_stone_slab`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Sky Stone Small Brick (`ae2:sky_stone_small_brick`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Sky Stone Small Brick Slab (`ae2:sky_stone_small_brick_slab`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Sky Stone Small Brick Stairs (`ae2:sky_stone_small_brick_stairs`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Sky Stone Small Brick Wall (`ae2:sky_stone_small_brick_wall`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Sky Stone Stairs (`ae2:sky_stone_stairs`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Sky Stone Tank (`ae2:sky_stone_tank`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Sky Stone Wall (`ae2:sky_stone_wall`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Small Certus Quartz Bud (`ae2:small_quartz_bud`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Smooth Certus Quartz Block (`ae2:smooth_quartz_block`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Smooth Certus Quartz Slab (`ae2:smooth_quartz_slab`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Smooth Certus Quartz Stairs (`ae2:smooth_quartz_stairs`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Smooth Certus Quartz Wall (`ae2:smooth_quartz_wall`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Sky Stone Block (`ae2:smooth_sky_stone_block`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Sky Stone Block Chest (`ae2:smooth_sky_stone_chest`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Sky Stone Block Slab (`ae2:smooth_sky_stone_slab`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Sky Stone Block Stairs (`ae2:smooth_sky_stone_stairs`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Sky Stone Block Wall (`ae2:smooth_sky_stone_wall`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Spatial Anchor (`ae2:spatial_anchor`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Spatial IO Port (`ae2:spatial_io_port`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Spatial Pylon (`ae2:spatial_pylon`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Tiny TNT (`ae2:tiny_tnt`) | Same | Lit by a redstone block it destroys stone around it (`docs/evidence/ae2-base/ae2-base-reverify-5b593a9.log`) |
| Vibration Chamber (`ae2:vibration_chamber`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Wireless Access Point (`ae2:wireless_access_point`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |

## Item

| Feature | Status | Notes |
|---|---|---|
| Advanced Card (`ae2:advanced_card`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Annihilation Core (`ae2:annihilation_core`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Annihilation Plane (`ae2:annihilation_plane`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Basic Card (`ae2:basic_card`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Black ME Covered Cable (`ae2:black_covered_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Black ME Dense Covered Cable (`ae2:black_covered_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Black ME Glass Cable (`ae2:black_glass_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Black Lumen Paint Ball (`ae2:black_lumen_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Black Paint Ball (`ae2:black_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Black ME Smart Cable (`ae2:black_smart_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Black ME Dense Smart Cable (`ae2:black_smart_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Blank Pattern (`ae2:blank_pattern`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Blue ME Covered Cable (`ae2:blue_covered_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Blue ME Dense Covered Cable (`ae2:blue_covered_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Blue ME Glass Cable (`ae2:blue_glass_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Blue Lumen Paint Ball (`ae2:blue_lumen_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Blue Paint Ball (`ae2:blue_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Blue ME Smart Cable (`ae2:blue_smart_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Blue ME Dense Smart Cable (`ae2:blue_smart_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Brown ME Covered Cable (`ae2:brown_covered_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Brown ME Dense Covered Cable (`ae2:brown_covered_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Brown ME Glass Cable (`ae2:brown_glass_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Brown Lumen Paint Ball (`ae2:brown_lumen_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Brown Paint Ball (`ae2:brown_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Brown ME Smart Cable (`ae2:brown_smart_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Brown ME Dense Smart Cable (`ae2:brown_smart_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Cable Anchor (`ae2:cable_anchor`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Energy Acceptor (`ae2:cable_energy_acceptor`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Interface (`ae2:cable_interface`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Pattern Provider (`ae2:cable_pattern_provider`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Calculation Processor (`ae2:calculation_processor`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Inscriber Calculation Press (`ae2:calculation_processor_press`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Capacity Card (`ae2:capacity_card`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 16k ME Storage Component (`ae2:cell_component_16k`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 1k ME Storage Component (`ae2:cell_component_1k`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 256k ME Storage Component (`ae2:cell_component_256k`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 4k ME Storage Component (`ae2:cell_component_4k`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 64k ME Storage Component (`ae2:cell_component_64k`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Certus Quartz Axe (`ae2:certus_quartz_axe`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Certus Quartz Crystal (`ae2:certus_quartz_crystal`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Certus Quartz Cutting Knife (`ae2:certus_quartz_cutting_knife`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Certus Quartz Dust (`ae2:certus_quartz_dust`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Certus Quartz Hoe (`ae2:certus_quartz_hoe`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Certus Quartz Pickaxe (`ae2:certus_quartz_pickaxe`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Certus Quartz Shovel (`ae2:certus_quartz_shovel`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Certus Quartz Sword (`ae2:certus_quartz_sword`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Certus Quartz Wrench (`ae2:certus_quartz_wrench`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Charged Certus Quartz Crystal (`ae2:charged_certus_quartz_crystal`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Charged Staff (`ae2:charged_staff`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Color Applicator (`ae2:color_applicator`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Conversion Monitor (`ae2:conversion_monitor`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Crafting Card (`ae2:crafting_card`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Crafting Pattern (`ae2:crafting_pattern`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Crafting Terminal (`ae2:crafting_terminal`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Creative ME Fluid Cell (`ae2:creative_fluid_cell`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Creative ME Item Cell (`ae2:creative_item_cell`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Cyan ME Covered Cable (`ae2:cyan_covered_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Cyan ME Dense Covered Cable (`ae2:cyan_covered_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Cyan ME Glass Cable (`ae2:cyan_glass_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Cyan Lumen Paint Ball (`ae2:cyan_lumen_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Cyan Paint Ball (`ae2:cyan_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Cyan ME Smart Cable (`ae2:cyan_smart_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Cyan ME Dense Smart Cable (`ae2:cyan_smart_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Dark Illuminated Panel (`ae2:dark_monitor`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Dev.DebugCard (`ae2:debug_card`) | Same | Id registered: given in game (`docs/evidence/ae2-base/ae2-base-reverify-5b593a9.log`). The tool's behaviour (behind `unsupportedDeveloperTools`) was not exercised |
| Dev.Eraser (`ae2:debug_eraser`) | Same | Id registered: given in game (`docs/evidence/ae2-base/ae2-base-reverify-5b593a9.log`). The tool's behaviour (behind `unsupportedDeveloperTools`) was not exercised |
| Dev.MeteoritePlacer (`ae2:debug_meteorite_placer`) | Same | Id registered: given in game (`docs/evidence/ae2-base/ae2-base-reverify-5b593a9.log`). The tool's behaviour (behind `unsupportedDeveloperTools`) was not exercised |
| Dev.ReplicatorCard (`ae2:debug_replicator_card`) | Same | Id registered: given in game (`docs/evidence/ae2-base/ae2-base-reverify-5b593a9.log`). The tool's behaviour (behind `unsupportedDeveloperTools`) was not exercised |
| Ender Dust (`ae2:ender_dust`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Energy Card (`ae2:energy_card`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Energy Level Emitter (`ae2:energy_level_emitter`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Engineering Processor (`ae2:engineering_processor`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Inscriber Engineering Press (`ae2:engineering_processor_press`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Entropy Manipulator (`ae2:entropy_manipulator`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Equal Distribution Card (`ae2:equal_distribution_card`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Export Bus (`ae2:export_bus`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Cable Facade (`ae2:facade`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Energy P2P Tunnel (`ae2:fe_p2p_tunnel`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Fluid Cell Housing (`ae2:fluid_cell_housing`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Fluid P2P Tunnel (`ae2:fluid_p2p_tunnel`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 16k ME Fluid Storage Cell (`ae2:fluid_storage_cell_16k`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 1k ME Fluid Storage Cell (`ae2:fluid_storage_cell_1k`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 256k ME Fluid Storage Cell (`ae2:fluid_storage_cell_256k`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 4k ME Fluid Storage Cell (`ae2:fluid_storage_cell_4k`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 64k ME Fluid Storage Cell (`ae2:fluid_storage_cell_64k`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Fluix Axe (`ae2:fluix_axe`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Fluix ME Covered Cable (`ae2:fluix_covered_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Fluix ME Dense Covered Cable (`ae2:fluix_covered_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Fluix Crystal (`ae2:fluix_crystal`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Fluix Dust (`ae2:fluix_dust`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Fluix ME Glass Cable (`ae2:fluix_glass_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Fluix Hoe (`ae2:fluix_hoe`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Fluix Pearl (`ae2:fluix_pearl`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Fluix Pickaxe (`ae2:fluix_pickaxe`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Fluix Shovel (`ae2:fluix_shovel`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Fluix ME Smart Cable (`ae2:fluix_smart_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Fluix ME Dense Smart Cable (`ae2:fluix_smart_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Fluix Sword (`ae2:fluix_sword`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Fluix Upgrade (`ae2:fluix_upgrade_smithing_template`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Formation Core (`ae2:formation_core`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Formation Plane (`ae2:formation_plane`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Fuzzy Card (`ae2:fuzzy_card`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Gray ME Covered Cable (`ae2:gray_covered_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Gray ME Dense Covered Cable (`ae2:gray_covered_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Gray ME Glass Cable (`ae2:gray_glass_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Gray Lumen Paint Ball (`ae2:gray_lumen_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Gray Paint Ball (`ae2:gray_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Gray ME Smart Cable (`ae2:gray_smart_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Gray ME Dense Smart Cable (`ae2:gray_smart_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Green ME Covered Cable (`ae2:green_covered_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Green ME Dense Covered Cable (`ae2:green_covered_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Green ME Glass Cable (`ae2:green_glass_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Green Lumen Paint Ball (`ae2:green_lumen_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Green Paint Ball (`ae2:green_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Green ME Smart Cable (`ae2:green_smart_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Green ME Dense Smart Cable (`ae2:green_smart_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Guide (`ae2:guide`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Import Bus (`ae2:import_bus`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Inverted Toggle Bus (`ae2:inverted_toggle_bus`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Inverter Card (`ae2:inverter_card`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Item Cell Housing (`ae2:item_cell_housing`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Item P2P Tunnel (`ae2:item_p2p_tunnel`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 16k ME Item Storage Cell (`ae2:item_storage_cell_16k`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 1k ME Item Storage Cell (`ae2:item_storage_cell_1k`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 256k ME Item Storage Cell (`ae2:item_storage_cell_256k`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 4k ME Item Storage Cell (`ae2:item_storage_cell_4k`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 64k ME Item Storage Cell (`ae2:item_storage_cell_64k`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Level Emitter (`ae2:level_emitter`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Light Blue ME Covered Cable (`ae2:light_blue_covered_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Light Blue ME Dense Covered Cable (`ae2:light_blue_covered_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Light Blue ME Glass Cable (`ae2:light_blue_glass_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Light Blue Lumen Paint Ball (`ae2:light_blue_lumen_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Light Blue Paint Ball (`ae2:light_blue_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Light Blue ME Smart Cable (`ae2:light_blue_smart_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Light Blue ME Dense Smart Cable (`ae2:light_blue_smart_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Light Gray ME Covered Cable (`ae2:light_gray_covered_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Light Gray ME Dense Covered Cable (`ae2:light_gray_covered_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Light Gray ME Glass Cable (`ae2:light_gray_glass_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Light Gray Lumen Paint Ball (`ae2:light_gray_lumen_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Light Gray Paint Ball (`ae2:light_gray_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Light Gray ME Smart Cable (`ae2:light_gray_smart_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Light Gray ME Dense Smart Cable (`ae2:light_gray_smart_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Light P2P Tunnel (`ae2:light_p2p_tunnel`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Lime ME Covered Cable (`ae2:lime_covered_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Lime ME Dense Covered Cable (`ae2:lime_covered_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Lime ME Glass Cable (`ae2:lime_glass_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Lime Lumen Paint Ball (`ae2:lime_lumen_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Lime Paint Ball (`ae2:lime_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Lime ME Smart Cable (`ae2:lime_smart_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Lime ME Dense Smart Cable (`ae2:lime_smart_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Logic Processor (`ae2:logic_processor`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Inscriber Logic Press (`ae2:logic_processor_press`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Magenta ME Covered Cable (`ae2:magenta_covered_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Magenta ME Dense Covered Cable (`ae2:magenta_covered_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Magenta ME Glass Cable (`ae2:magenta_glass_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Magenta Lumen Paint Ball (`ae2:magenta_lumen_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Magenta Paint Ball (`ae2:magenta_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Magenta ME Smart Cable (`ae2:magenta_smart_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Magenta ME Dense Smart Cable (`ae2:magenta_smart_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Matter Ball (`ae2:matter_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Matter Cannon (`ae2:matter_cannon`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME P2P Tunnel (`ae2:me_p2p_tunnel`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Memory Card (`ae2:memory_card`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Meteorite Compass (`ae2:meteorite_compass`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Bright Illuminated Panel (`ae2:monitor`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Inscriber Name Press (`ae2:name_press`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Nether Quartz Axe (`ae2:nether_quartz_axe`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Nether Quartz Cutting Knife (`ae2:nether_quartz_cutting_knife`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Nether Quartz Hoe (`ae2:nether_quartz_hoe`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Nether Quartz Pickaxe (`ae2:nether_quartz_pickaxe`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Nether Quartz Shovel (`ae2:nether_quartz_shovel`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Nether Quartz Sword (`ae2:nether_quartz_sword`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Nether Quartz Wrench (`ae2:nether_quartz_wrench`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Network Tool (`ae2:network_tool`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Orange ME Covered Cable (`ae2:orange_covered_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Orange ME Dense Covered Cable (`ae2:orange_covered_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Orange ME Glass Cable (`ae2:orange_glass_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Orange Lumen Paint Ball (`ae2:orange_lumen_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Orange Paint Ball (`ae2:orange_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Orange ME Smart Cable (`ae2:orange_smart_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Orange ME Dense Smart Cable (`ae2:orange_smart_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Pattern Access Terminal (`ae2:pattern_access_terminal`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Pattern Encoding Terminal (`ae2:pattern_encoding_terminal`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Pink ME Covered Cable (`ae2:pink_covered_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Pink ME Dense Covered Cable (`ae2:pink_covered_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Pink ME Glass Cable (`ae2:pink_glass_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Pink Lumen Paint Ball (`ae2:pink_lumen_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Pink Paint Ball (`ae2:pink_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Pink ME Smart Cable (`ae2:pink_smart_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Pink ME Dense Smart Cable (`ae2:pink_smart_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 16k Portable Fluid Cell (`ae2:portable_fluid_cell_16k`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 1k Portable Fluid Cell (`ae2:portable_fluid_cell_1k`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 256k Portable Fluid Cell (`ae2:portable_fluid_cell_256k`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 4k Portable Fluid Cell (`ae2:portable_fluid_cell_4k`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 64k Portable Fluid Cell (`ae2:portable_fluid_cell_64k`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 16k Portable Item Cell (`ae2:portable_item_cell_16k`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 1k Portable Item Cell (`ae2:portable_item_cell_1k`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 256k Portable Item Cell (`ae2:portable_item_cell_256k`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 4k Portable Item Cell (`ae2:portable_item_cell_4k`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 64k Portable Item Cell (`ae2:portable_item_cell_64k`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Printed Calculation Circuit (`ae2:printed_calculation_processor`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Printed Engineering Circuit (`ae2:printed_engineering_processor`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Printed Logic Circuit (`ae2:printed_logic_processor`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Printed Silicon (`ae2:printed_silicon`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Processing Pattern (`ae2:processing_pattern`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Purple ME Covered Cable (`ae2:purple_covered_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Purple ME Dense Covered Cable (`ae2:purple_covered_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Purple ME Glass Cable (`ae2:purple_glass_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Purple Lumen Paint Ball (`ae2:purple_lumen_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Purple Paint Ball (`ae2:purple_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Purple ME Smart Cable (`ae2:purple_smart_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Purple ME Dense Smart Cable (`ae2:purple_smart_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Quantum Entangled Singularity (`ae2:quantum_entangled_singularity`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Quartz Fiber (`ae2:quartz_fiber`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Red ME Covered Cable (`ae2:red_covered_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Red ME Dense Covered Cable (`ae2:red_covered_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Red ME Glass Cable (`ae2:red_glass_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Red Lumen Paint Ball (`ae2:red_lumen_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Red Paint Ball (`ae2:red_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Red ME Smart Cable (`ae2:red_smart_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Red ME Dense Smart Cable (`ae2:red_smart_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Redstone Card (`ae2:redstone_card`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Redstone P2P Tunnel (`ae2:redstone_p2p_tunnel`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Illuminated Panel (`ae2:semi_dark_monitor`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Silicon (`ae2:silicon`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Inscriber Silicon Press (`ae2:silicon_press`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Singularity (`ae2:singularity`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Sky Stone Dust (`ae2:sky_dust`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Smithing Table Pattern (`ae2:smithing_table_pattern`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 128³ Spatial Component (`ae2:spatial_cell_component_128`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 16³ Spatial Component (`ae2:spatial_cell_component_16`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 2³ Spatial Component (`ae2:spatial_cell_component_2`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 128³ Spatial Storage Cell (`ae2:spatial_storage_cell_128`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 16³ Spatial Storage Cell (`ae2:spatial_storage_cell_16`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| 2³ Spatial Storage Cell (`ae2:spatial_storage_cell_2`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Acceleration Card (`ae2:speed_card`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Stonecutting Pattern (`ae2:stonecutting_pattern`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Storage Bus (`ae2:storage_bus`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Storage Monitor (`ae2:storage_monitor`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Terminal (`ae2:terminal`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| ME Toggle Bus (`ae2:toggle_bus`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| View Cell (`ae2:view_cell`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Overflow Destruction Card (`ae2:void_card`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| White ME Covered Cable (`ae2:white_covered_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| White ME Dense Covered Cable (`ae2:white_covered_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| White ME Glass Cable (`ae2:white_glass_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| White Lumen Paint Ball (`ae2:white_lumen_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| White Paint Ball (`ae2:white_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| White ME Smart Cable (`ae2:white_smart_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| White ME Dense Smart Cable (`ae2:white_smart_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Wireless Booster (`ae2:wireless_booster`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Wireless Crafting Terminal (`ae2:wireless_crafting_terminal`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Wireless Receiver (`ae2:wireless_receiver`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Wireless Terminal (`ae2:wireless_terminal`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Wrapped Generic Stack (`ae2:wrapped_generic_stack`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Yellow ME Covered Cable (`ae2:yellow_covered_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Yellow ME Dense Covered Cable (`ae2:yellow_covered_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Yellow ME Glass Cable (`ae2:yellow_glass_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Yellow Lumen Paint Ball (`ae2:yellow_lumen_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Yellow Paint Ball (`ae2:yellow_paint_ball`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Yellow ME Smart Cable (`ae2:yellow_smart_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |
| Yellow ME Dense Smart Cable (`ae2:yellow_smart_dense_cable`) | Same | Registered with Java's id, recipe and model; stage 1 content test (every block placed, every item given) |

## Network

| Feature | Status | Notes |
|---|---|---|
| Controller multiblock, 32 channels a face, dense cables | Same | Stage 2 test |
| Ad-hoc networks without a controller (8 channels) | Same | Stage 2 test |
| Channel modes (`channels` option, `/ae2 channelmode`) | Same | `default`, `x2` and `infinite` counted on 11 interfaces with and without a controller, and `common.json` plus `/ae2 reloadconfig` has the same effect (20 checks; `docs/evidence/ae2-base/net_power/README.md`, `docs/evidence/ae2-base/net_power/ae2-net-power-b2ce35f.log`). `x3` and `x4` not run |
| Energy acceptor, power draw and idle draw values | Same | Stage 2 test; idle draws spot-checked against Java |
| Energy cells and dense cells: storage, fill look, comparator output | Same | Vibration chambers charge both cells and AE, look and comparator keep after a restart (`docs/evidence/ae2-base/net_power/README.md`). Fixed in `d104913`: an empty or charged energy cell and an empty dense cell beside a creative cell show their own fill, `fullness=0` and comparator 0 when empty (`docs/evidence/ae2-base/fixes_reverify/README.md`, `docs/evidence/ae2-base/fixes_reverify/ae2-fixes-reverify-3b310bd.log`) |
| Cable colours and the colour applicator recolouring cables | Same | Stage 2 and 8 tests |
| Cable bus: parts and facades share one block, each with its own hit box and menu | Same | Stage 8 test; in-game rounds 3 and 4 (2026-11-27) |
| Facades of any full block | Same | Stage 8 test |
| Parts and facades placed onto a cable bus from the block beside it (PartPlacement) | Same | A terminal, a facade and an export bus used on the block beside a cable bus go onto the right side and become active nodes (7 checks; `docs/evidence/ae2-base/net_power/README.md`). Creative mode only: item use was not checked |
| Quantum network bridge | Same | Two bridges 31 blocks apart, and across the nether, carry the network and its storage both ways; removing a singularity cuts them (20 checks; `docs/evidence/ae2-base/net_power/README.md`). Singularities got their frequency by command; not checked across a restart or with the far chunk unloaded |
| P2P tunnels: ME, item, fluid, FE, redstone, light | Same | Stage 4 test |
| Memory card copying settings between parts and tunnels | Same | Stage 7 bus checks |
| Idle devices sleep until they have work (TickRates) | Same | AE2's own `AE2_PERF` timing: 4.5 block entity runs a tick with no buses, 6.7 with 40 idle import buses, 12.1 with them working; an idle bus took a new item after 30 ticks (7 checks; `docs/evidence/ae2-base/net_power/README.md`). Measured with import buses only |
| Helper blocks `ae2:hz_*` registered for worlds saved before the single cable block | Deliberate difference | Extra ids Java doesn't have, kept so old worlds load. After the S2 cut they cost 917 block states (was 49,472). Migration checked in game: `hz_fcable_*`, `hz_fcb*`, `hz_fcl*` and plain cable blocks become cable buses after a restart (`docs/evidence/ae2-base/ae2-base-reverify-5b593a9.log`) |

## Storage

| Feature | Status | Notes |
|---|---|---|
| ME drive with item and fluid cells of every size (bytes and types as Java) | Same | Stage 3 test |
| ME chest | Same | Stage 3 test |
| Upgrade cards in cells (partition, fuzzy, inverter, equal distribution, void) | Same | Cell workbench stage 4 test |
| Portable item and fluid cells (item menus) | Same | Both open their "Portable Cell" screen on use; items and 1000 mB of water go in and come out, and survival moves cost charge (`docs/evidence/ae2-base/storage_devices/README.md`, `docs/evidence/ae2-base/storage_devices/ae2-storage-devices-9ce4e60.log`) |
| ME IO port | Same | Filling and emptying, the three fullness modes, speed cards and the redstone card all behave as set (`docs/evidence/ae2-base/storage_devices/README.md`). Low-signal and pulse redstone modes and hopper automation not tried |
| Storage bus (external inventories, priority, filters) | Same | Stage 4 test. S0 run: an insert-only bus that shows all items lists a chest's logs but extracts none (`docs/evidence/ae2-base/ae2-planner-aaf10fa.log`) |
| Import and export buses with speed, capacity, fuzzy, redstone and crafting cards | Same | Stage 4 test (crafting card: untested) |
| ME interface (stocking items and fluids) | Same | Stage 4 test |
| Level emitter | Same | Stage 4 test |
| Energy level emitter | Same | Lights a redstone lamp while the network has energy and stops when it is gone (`docs/evidence/ae2-base/ae2-base-reverify-5b593a9.log`); thresholds and the crafting mode not exercised |
| Formation plane (fake player use, facing, components) | Deliberate difference | Stage 7 test; when its owner is online it acts as AE2's default fake player (Sunrise makes no fake player with an online player's UUID). Up and down planes may turn signs, banners and skulls differently: fixed on Sunrise main ([sunrise#7562](https://github.com/sunrise-org/sunrise/issues/7562)), in no Dev build yet |
| Annihilation plane (enchantments, fluids, waterlogged blocks) | Same | Stage 7 planes test |
| Toggle buses and quartz fiber | Same | The toggle bus joins its front side only with redstone, the inverted one only without it; a quartz fiber shares power but keeps two grids apart (18 checks; `docs/evidence/ae2-base/net_power/README.md`) |
| Condenser (matter balls, singularities) | Same | Trash mode, a matter ball from 256 items with a 1k component and a singularity with a 64k one, fed by hand and by a hopper (`docs/evidence/ae2-base/storage_devices/README.md`). The singularity's power was seeded with `/data merge`; fluid input not tried |

## Screens

| Feature | Status | Notes |
|---|---|---|
| ME terminal: search with `$` tags and `#` tooltips, sorting, view modes, styles | Same | In-game rounds 3 and 4 |
| Crafting terminal | Same | Stage 3 test |
| Pattern encoding terminal | Same | Stage 5 test |
| Pattern access terminal | Same | The terminal joins the network, lists the provider and its 9 slots, and moves a processing pattern in and out (`docs/evidence/ae2-base/storage_devices/README.md`). Shift-click and display modes not tried |
| Wireless terminals, wireless crafting terminal and access point range | Same | Linking, range 16 without boosters, 24 with 4 and 80 with 16, and an open terminal closing when the range drops (`docs/evidence/ae2-base/storage_devices/README.md`). Creative only, so no flat-battery case |
| Sub-screens: craft amount, craft confirm, priority, terminal settings | Same | Priority on the drive and interface (value read back), terminal settings, craft amount and craft confirm for an item and for a fluid, through to a started job (`docs/evidence/ae2-base/screens_visuals/README.md`, `docs/evidence/ae2-base/screens_visuals/ae2-screens-visuals-1253eb6.log`). The storage bus's priority value was not read back |
| Fluids drawn in screens (pattern outputs, gauges) | Same | Fixed in `d104913`: lava and water in the terminal grid, craft amount, craft confirm, crafting status and the encoder's processing output are textured sprites (9 to 49 colours each, no magenta; `docs/evidence/ae2-base/fixes_reverify/README.md`); the interface's tank was textured already (`docs/evidence/ae2-base/screens_visuals/README.md`) |
| Terminal client options (style saved, margin, large font, coloured crafting status) | Same | Style cycling, margin, large font and the coloured crafting status all change the screen and are saved in `client.json`, and still hold after a restart (`docs/evidence/ae2-base/screens_visuals/README.md`). The style button does not resize the open window until it is reopened (noted there) |
| Network tool and its network status screen | Same | Stage 7 tool test |
| Part and facade placement preview (`showPlacementPreview`) | Same | Parts draw their preview (`docs/evidence/ae2-base/screens_visuals/README.md`); a facade on a cable bus made from the cable item draws its preview with the option on and none with it off (1218 pixels differ), and a facade aimed at the floor draws none (`docs/evidence/ae2-base/fixes_reverify/README.md`) |

## Autocrafting

| Feature | Status | Notes |
|---|---|---|
| Crafting CPUs (storage, co-processing units, monitor), forming and unforming | Same | Stage 5 test. S2 re-run after the block-state cut: all 8 crafting blocks (1k to 256k storage, unit, accelerator, monitor) off the barrel template form, are powered, open the CPU screen, start a job and stay formed across a restart (`docs/evidence/ae2-base/ae2-base-reverify-5b593a9.log`) |
| Crafting plan, missing items, starting a job | Same | Stage 5 test |
| Pattern provider (block and part), blocking mode | Same | Stage 5 test |
| Molecular assembler with acceleration cards | Same | Stage 5 test |
| Crafting CPUs named in an anvil | Same | Fixed in `d104913`: a 4k crafting storage renamed "Big Brain" in an anvil forms a CPU that Crafting Status lists as "Big Brain" (unnamed: "CPU #1"; `docs/evidence/ae2-base/fixes_reverify/README.md`, `docs/evidence/ae2-base/fixes_reverify/ae2-fixes-reverify-3b310bd.log`). The craft-confirm CPU button's name was not checked |
| `craftingCalculationTimePerTick`: plans worked out over several ticks | Same | Worker-thread planner: a 600000-nugget plan spreads over ticks, cancels, ends cleanly across a restart, and 1 ms / 5 ms / 20 ms take 1126 / 223 / 69 ticks (`docs/evidence/ae2-base/ae2-planner-aaf10fa.log`). The player screen (CraftConfirm Calculating / Cancel) was not exercised |
| `craftingSimulatedExtraction`: the planner simulates extraction | Same | An insert-only storage bus that shows all items: off plans from its 4 logs and Start fails on the missing logs; on the plan is partial with 4 logs missing (`docs/evidence/ae2-base/ae2-planner-aaf10fa.log`). The player screen (CraftErrorScreen) was not exercised |

## World

| Feature | Status | Notes |
|---|---|---|
| Inscriber and its presses and processors | Same | In-game rounds; test plot `inscriber` |
| Charger | Same | Stage 7 test |
| Vibration chamber | Same | Four coal burn and deliver 32,000 AE into an energy cell on a network that had none, and that AE powers an interface (9 checks; `docs/evidence/ae2-base/net_power/README.md`). Other fuels and the cards' effect not measured |
| Crystal growth accelerator | Same | Stage 7 world test |
| Budding certus quartz growth | Same | Stage 7 world test |
| In-world transformation (fluix crystals in water) | Same | Transformation timing test (60 ticks as Java) |
| Entropy manipulator | Same | Stage 7 world test |
| Matter cannon ammo and damage | Same | The 68 `ae2:matter_cannon` recipes ship as in Java and a data pack adds, overrides and removes ammo. Copper nuggets (`c:copper_nuggets`) are accepted and break blocks; a pack overriding the weight to 1 breaks nothing; a pack removing the recipe makes an empty cannon refuse copper (`docs/evidence/ae2-base/ae2-base-reverify-5b593a9.log`). Finding: a pack enabled with `datapack enable` applies only after `/reload` |
| Paint balls and painted surfaces | Same | Paint balls leave splotches saved as Java's `dots` bytes, lumen paint lights, the colour applicator recolours and cleans cables and wool (19 checks; `docs/evidence/ae2-base/world_tools/README.md`, `docs/evidence/ae2-base/world_tools/ae2-world-tools-1406262.log`). Applicator mouse wheel and dispenser paint not tried |
| Meteorites placed during world generation, mysterious cube, meteorite compass | Same | A new default world has an `ae2:meteorite` and a mysterious cube; the compass needle follows it; mining the cube drops the four presses (13 checks; `docs/evidence/ae2-base/world_tools/README.md`). One world and seed only |
| Sky stone chest and tank | Same | Both chests open, store and return a stack and draw an open lid (`docs/evidence/ae2-base/screens_visuals/README.md`). Fixed in `d104913`: a water bucket on the tank draws the water at once, with no restart (7722 blue pixels against 0 empty; `docs/evidence/ae2-base/fixes_reverify/README.md`); bucket amounts, capacity and restart were shown in `docs/evidence/ae2-base/screens_visuals/README.md` |
| Fluix Researcher villager and its trades | Same | Stage 7 researcher test |
| Tiny TNT | Same | Lit by a redstone block it destroys stone around it (`docs/evidence/ae2-base/ae2-base-reverify-5b593a9.log`) |
| Cutting knife and name press | Same | Fixed in `e9a61a7`: the certus knife has 50 uses (`max_damage=50`), wears by 1 per press, and five presses in a row all say `Sparky` in full; the inscriber prints the name (13 checks; `docs/evidence/ae2-base/fixes_reverify/README.md`). The nether knife was not tried |
| Crank, light detector, quartz fixture (sparks) | Untested | The crank, the light detector (9 in daylight, 0 at night) and the fixture's light 14 pass (`docs/evidence/ae2-base/world_tools/README.md`), but the fixture's sparks do not appear: 0 of 80 frames with 45 fixtures, and also 0 with 285 (`docs/evidence/ae2-base/fixes_reverify/README.md`). Stays Untested until the sparks show |
| Spatial IO port, pylons and the spatial storage dimension | Engine-blocked | Regions move over a few ticks, not one; a plot's entities move only once the spatial level is active ([sunrise#6121](https://github.com/sunrise-org/sunrise/issues/6121): fixed on Sunrise main, in no Dev build yet) |
| Spatial anchor | Same | Lights, holds its network's two chunks and keeps them loaded with the player 2800 blocks away; broken, the chunk unloads (8 checks; `docs/evidence/ae2-base/world_tools/README.md`). Fixed in `e9a61a7`: the screen's Network Statistics have no `%s` (one screenshot; `docs/evidence/ae2-base/fixes_reverify/README.md`). Not tried across a restart, the overlay button or the random tick option |
| Advancements | Same | Root, Presses, Charger, Network Apprentice and Spatial Explorer go from unearned to earned and Controller stays unearned (9 checks; `docs/evidence/ae2-base/world_tools/README.md`). The other advancements not triggered |

## Integration

| Feature | Status | Notes |
|---|---|---|
| W guide (through the GuideME library) | Deliberate difference | 27 of 120 pages lack their box, line and diamond annotations |
| JEI: recipe categories, terminal transfer, search sync | Engine-blocked | Builds for Dev 814d486 contain no JEI code: the engine never enables the `jei` feature for the built-in JEI ([sunrise#8081](https://github.com/sunrise-org/sunrise/issues/8081)). Apart from that, the transformation, entropy, certus growth and condenser pages are written from files and don't follow data packs |
| Jade lines for parts, networks and machines | Same | Stage 7 bus checks |

## Config

| Feature | Status | Notes |
|---|---|---|
| Config files `common.json` and `client.json` with Java's 74 keys and defaults | Same | Compared key by key with the Fabric jar |

## Commands

| Feature | Status | Notes |
|---|---|---|
| `/ae2` commands: list, reloadconfig, tickmonitor, channelmode, spatial (no plots) | Same | Each ran and answered as expected; `channelmode x2` was written to `common.json` (`docs/evidence/ae2-base/ae2-base-reverify-5b593a9.log`) |
| `/ae2 chunklogger` output and `/ae2 spatial` info, tp, tpback and givecell | Same | Chunk logger lines in the game log and the spatial subcommands on a real plot (28 checks; `docs/evidence/ae2-base/world_tools/README.md`) |
| Developer test commands and test plots (`/ae2 setuptestworld`, test meteorites) | Deliberate difference | The commands work: they exist only with `unsupportedDeveloperTools`, and `setuptestworld`, `testmeteorites` and `compass` ran (18 checks; `docs/evidence/ae2-base/world_tools/README.md`). Only 5 of Java's test plots exist |
