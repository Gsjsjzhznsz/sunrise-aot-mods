# Modern Markings: parity with the Java mod

Audited 2026-12-05 against GTNH's [ModernMarkings](https://github.com/GTNewHorizons/ModernMarkings) 0.4.0 (Minecraft 1.7.10, commit `cfba350`).

**Parity: 96% (198 of 206 rows are Same)** for the current source, version 0.4.2, which is **not released yet**. The released v0.4.0 and v0.4.1-alpha.1 scored 89% (184 of 206): they take only oak planks, allow markings on glass and differ on wall placement.

170 of the rows are the individual marking blocks. Counting only the 36 item and behaviour rows, 28 are Same (78%), 5 Differ and 3 are Untested.

No rows are Missing or Engine-blocked. The original has no screen, config option, command, entity or world generation. The in-game guide is an addition of this port and is not counted.

Evidence: in-game runs on the Windows PC with Sunrise Dev `814d486`, package sha256 `e51c8022e584e26c5eb93fa3dc3721cd29d1e8d8270e8358e9e588b126fd7f93` (source commit `595ef093260c`, local until release): `tests/ingame.sh` 53 of 53 checks, reload 51 of 51, `tests/extra.sh` 7 of 7, 0 panics. Step and screenshot names below refer to those runs.

## Items and behaviour

| Feature | Status | Evidence or difference |
|---|---|---|
| Chalk item: name, icon, stacks to 64, no use | Same | PC extra phase: stacks 64 + 6, using it places nothing (x4_chalk) |
| Creative tab: name, chalk icon, item order | Same | PC screenshot x5_creative_tab: "Modern Markings Mod", chalk icon, original order |
| Floor marking lies on the floor with the top of the texture toward where the placer looked | Same | PC step 2 and screenshots 14_* |
| Wall marking lies on the wall and reads correctly from the front | Same | PC screenshots x2_wall_north, south, west, east: the letter F reads correctly |
| Thickness of the overlay | Differs | 0.1 pixel, original 0.008 pixel |
| Item in inventory and hand | Differs | Flat icon of the texture; the original drew a tilted flat tile |
| Floor marking turns to face the placer (four directions) | Same | PC step 2: north, south, east, west PASS |
| Which blocks can hold a floor marking | Same | PC step 3: refused on bottom slab, fence, glass, glowstone, ice, leaves, redstone block; held by top slab, top stairs, planks, hopper, stone |
| Floor marking drops when the block below is removed | Same | PC step 4 |
| Wall marking placed by clicking a wall | Same | PC step 5: east and west faces (needs the wall in the look direction, as MarkingWall) |
| Wall marking placed by clicking the floor or ceiling | Same | PC step 5: faces along the look direction, drops at the next update with nothing behind; nothing without a wall ahead |
| Which blocks can hold a wall marking | Same | PC step 5: refused on glass; same solid-face rule as floor markings |
| Wall marking drops when its wall is removed | Same | PC step 6 |
| No collision | Same | PC step 7 |
| Not climbable | Same | PC step 7 |
| Targeting outline of a floor marking | Differs | Thin visible outline; the original drew it at the world origin, so none was visible |
| Targeting outline of a wall marking | Same | PC extra phase: targeted on all four facings; 0.01 block as the original |
| Breaks instantly with anything and drops itself | Same | PC step 8: as fast as a torch (1 tick), drops itself |
| No blast resistance | Same | PC step 12d: destroyed by TNT |
| Stone sounds for place, break and step | Untested | Set in the block data; tests run muted |
| Water washes floor markings away | Same | PC step 12 |
| Water and lava wash wall markings away | Same | PC step 12b |
| Lava washes floor markings away | Same | PC step 12b |
| Nearby lava can set the marking on fire | Same | PC step 12f: fire appears beside lava; none on bare stone |
| Pistons push markings | Same | PC step 12c: pushed one cell, facing kept |
| Colour on maps | Same | PC screenshot x1_map: floor and wall markings the same grey as cobweb (the cloth colour), not white |
| Emits no light | Same | PC step 12e: block light 0 in a closed cell |
| Marking items stack to 64 | Same | PC steps 9 and 10 |
| Placed markings and their facing survive save and reload | Same | PC reload phase: 51 of 51 identical; also from a world saved with v0.4.1-alpha.1 |
| Crafting recipe for 64 Exit floor markings | Same | PC step 9, with birch planks |
| Crafting recipe for 64 Exit wall markings | Same | PC step 9, with birch planks |
| Changing floor markings into each other (Chisel group "Floor blocks") | Differs | Stonecutter instead of Chisel |
| Changing wall markings into each other (Chisel group "Wall blocks") | Differs | Stonecutter instead of Chisel |
| Burns in a furnace for 4 ticks | Same | PC step 11 |
| Recipes listed in the recipe viewer (NEI in the original, JEI here) | Untested | JEI was not active in the test profile |
| Block name shown by the look-at overlay (Waila in the original, Jade here) | Untested | Not tested with Jade |

## Marking blocks

For each block: the name and texture were compared with the original's files (identical), and the block was placed in game on the PC (step 1: all 170).

| Block | Kind | ID | Status |
|---|---|---|---|
| Black Line Floor Marking | Floor | `floor_marking_black_singleline` | Same |
| White Arrow Floor Marking | Floor | `floor_marking_white_arrow` | Same |
| White Lane Floor Marking | Floor | `floor_marking_white_lane` | Same |
| White Lane Cross Floor Marking | Floor | `floor_marking_white_lane_cross` | Same |
| White Line Floor Marking | Floor | `floor_marking_white_singleline` | Same |
| White Square Floor Marking | Floor | `floor_marking_white_square` | Same |
| White Hazard Line Floor Marking | Floor | `floor_marking_whiteblack_hazardline` | Same |
| No Entry Floor Marking | Floor | `floor_marking_noentry` | Same |
| No Step Floor Marking | Floor | `floor_marking_nostep` | Same |
| Exit Floor Marking | Floor | `floor_marking_exit` | Same |
| Yellow Arrow Floor Marking | Floor | `floor_marking_yellow_arrow` | Same |
| Yellow Hazard Line Floor Marking | Floor | `floor_marking_yellow_hazardline` | Same |
| Yellow Lane Floor Marking | Floor | `floor_marking_yellow_lane` | Same |
| Yellow Sideline Floor Marking | Floor | `floor_marking_yellow_sideline` | Same |
| Yellow Line Floor Marking | Floor | `floor_marking_yellow_singleline` | Same |
| Yellow Square Floor Marking | Floor | `floor_marking_yellow_square` | Same |
| Yellow Stripes Floor Marking | Floor | `floor_marking_yellow_stripes` | Same |
| Yellow T Crossing Floor Marking | Floor | `floor_marking_yellow_t_crossing` | Same |
| Yellow Crossing Floor Marking | Floor | `floor_marking_yellow_crossing` | Same |
| Yellow Turn Floor Marking | Floor | `floor_marking_yellow_turn` | Same |
| Yellow End Floor Marking | Floor | `floor_marking_yellow_end` | Same |
| Yellow Danger Floor Marking | Floor | `floor_marking_danger_yellow` | Same |
| White T Crossing Floor Marking | Floor | `floor_marking_white_t_crossing` | Same |
| White Crossing Floor Marking | Floor | `floor_marking_white_crossing` | Same |
| White Turn Floor Marking | Floor | `floor_marking_white_turn` | Same |
| White End Floor Marking | Floor | `floor_marking_white_end` | Same |
| White Sideline Floor Marking | Floor | `floor_marking_white_sideline` | Same |
| Green T Crossing Floor Marking | Floor | `floor_marking_green_t_crossing` | Same |
| Green Crossing Floor Marking | Floor | `floor_marking_green_crossing` | Same |
| Green Turn Floor Marking | Floor | `floor_marking_green_turn` | Same |
| Green End Floor Marking | Floor | `floor_marking_green_end` | Same |
| Green Sideline Floor Marking | Floor | `floor_marking_green_sideline` | Same |
| Green Square Floor Marking | Floor | `floor_marking_green_square` | Same |
| Green Hazard Line Floor Marking | Floor | `floor_marking_green_hazardline` | Same |
| Green Line Floor Marking | Floor | `floor_marking_green_singleline` | Same |
| Blue T Crossing Floor Marking | Floor | `floor_marking_blue_t_crossing` | Same |
| Blue Crossing Floor Marking | Floor | `floor_marking_blue_crossing` | Same |
| Blue Turn Floor Marking | Floor | `floor_marking_blue_turn` | Same |
| Blue End Floor Marking | Floor | `floor_marking_blue_end` | Same |
| Blue Sideline Floor Marking | Floor | `floor_marking_blue_sideline` | Same |
| Blue Square Floor Marking | Floor | `floor_marking_blue_square` | Same |
| Blue Hazard Line Floor Marking | Floor | `floor_marking_blue_hazardline` | Same |
| Blue Line Floor Marking | Floor | `floor_marking_blue_singleline` | Same |
| Red T Crossing Floor Marking | Floor | `floor_marking_red_t_crossing` | Same |
| Red Crossing Floor Marking | Floor | `floor_marking_red_crossing` | Same |
| Red Turn Floor Marking | Floor | `floor_marking_red_turn` | Same |
| Red End Floor Marking | Floor | `floor_marking_red_end` | Same |
| Red Sideline Floor Marking | Floor | `floor_marking_red_sideline` | Same |
| Red Square Floor Marking | Floor | `floor_marking_red_square` | Same |
| Red Hazard Line Floor Marking | Floor | `floor_marking_red_hazardline` | Same |
| Red Line Floor Marking | Floor | `floor_marking_red_singleline` | Same |
| Red Danger Floor Marking | Floor | `floor_marking_danger_red` | Same |
| Red X Floor Marking | Floor | `floor_marking_redx` | Same |
| Orange T Crossing Floor Marking | Floor | `floor_marking_orange_t_crossing` | Same |
| Orange Crossing Floor Marking | Floor | `floor_marking_orange_crossing` | Same |
| Orange Turn Floor Marking | Floor | `floor_marking_orange_turn` | Same |
| Orange End Floor Marking | Floor | `floor_marking_orange_end` | Same |
| Orange Sideline Floor Marking | Floor | `floor_marking_orange_sideline` | Same |
| Orange Square Floor Marking | Floor | `floor_marking_orange_square` | Same |
| Orange Hazard Line Floor Marking | Floor | `floor_marking_orange_hazardline` | Same |
| Orange Line Floor Marking | Floor | `floor_marking_orange_singleline` | Same |
| Letter A Floor Marking | Floor | `floor_marking_letter_a` | Same |
| Letter B Floor Marking | Floor | `floor_marking_letter_b` | Same |
| Letter C Floor Marking | Floor | `floor_marking_letter_c` | Same |
| Letter D Floor Marking | Floor | `floor_marking_letter_d` | Same |
| Letter E Floor Marking | Floor | `floor_marking_letter_e` | Same |
| Letter F Floor Marking | Floor | `floor_marking_letter_f` | Same |
| Letter G Floor Marking | Floor | `floor_marking_letter_g` | Same |
| Letter H Floor Marking | Floor | `floor_marking_letter_h` | Same |
| Letter I Floor Marking | Floor | `floor_marking_letter_i` | Same |
| Letter J Floor Marking | Floor | `floor_marking_letter_j` | Same |
| Letter K Floor Marking | Floor | `floor_marking_letter_k` | Same |
| Letter L Floor Marking | Floor | `floor_marking_letter_l` | Same |
| Letter M Floor Marking | Floor | `floor_marking_letter_m` | Same |
| Letter N Floor Marking | Floor | `floor_marking_letter_n` | Same |
| Letter O Floor Marking | Floor | `floor_marking_letter_o` | Same |
| Letter P Floor Marking | Floor | `floor_marking_letter_p` | Same |
| Letter Q Floor Marking | Floor | `floor_marking_letter_q` | Same |
| Letter R Floor Marking | Floor | `floor_marking_letter_r` | Same |
| Letter S Floor Marking | Floor | `floor_marking_letter_s` | Same |
| Letter T Floor Marking | Floor | `floor_marking_letter_t` | Same |
| Letter U Floor Marking | Floor | `floor_marking_letter_u` | Same |
| Letter V Floor Marking | Floor | `floor_marking_letter_v` | Same |
| Letter W Floor Marking | Floor | `floor_marking_letter_w` | Same |
| Letter X Floor Marking | Floor | `floor_marking_letter_x` | Same |
| Letter Y Floor Marking | Floor | `floor_marking_letter_y` | Same |
| Letter Z Floor Marking | Floor | `floor_marking_letter_z` | Same |
| Exit Wall Marking | Wall | `wall_marking_exit` | Same |
| Unit Wall Marking | Wall | `wall_marking_unit` | Same |
| First Aid Wall Marking | Wall | `wall_marking_first_aid` | Same |
| Fire Extinguisher Wall Marking | Wall | `wall_marking_fire_extinguisher` | Same |
| 0 Wall Marking | Wall | `wall_marking_number_0` | Same |
| 1 Wall Marking | Wall | `wall_marking_number_1` | Same |
| 2 Wall Marking | Wall | `wall_marking_number_2` | Same |
| 3 Wall Marking | Wall | `wall_marking_number_3` | Same |
| 4 Wall Marking | Wall | `wall_marking_number_4` | Same |
| 5 Wall Marking | Wall | `wall_marking_number_5` | Same |
| 6 Wall Marking | Wall | `wall_marking_number_6` | Same |
| 7 Wall Marking | Wall | `wall_marking_number_7` | Same |
| 8 Wall Marking | Wall | `wall_marking_number_8` | Same |
| 9 Wall Marking | Wall | `wall_marking_number_9` | Same |
| No. Wall Marking | Wall | `wall_marking_number_no` | Same |
| Numero Wall Marking | Wall | `wall_marking_number_numero` | Same |
| Dash Wall Marking | Wall | `wall_marking_number_dash` | Same |
| Comma Wall Marking | Wall | `wall_marking_number_comma` | Same |
| Period Wall Marking | Wall | `wall_marking_number_period` | Same |
| Chemical Wall Marking | Wall | `wall_marking_symbol_chemical` | Same |
| Electric Wall Marking | Wall | `wall_marking_symbol_electric` | Same |
| Fire Wall Marking | Wall | `wall_marking_symbol_fire` | Same |
| Fluid Wall Marking | Wall | `wall_marking_symbol_fluid` | Same |
| Frost Wall Marking | Wall | `wall_marking_symbol_frost` | Same |
| Gears Wall Marking | Wall | `wall_marking_symbol_gears` | Same |
| Laser Wall Marking | Wall | `wall_marking_symbol_laser` | Same |
| Magic Wall Marking | Wall | `wall_marking_symbol_magic` | Same |
| Mob Wall Marking | Wall | `wall_marking_symbol_mob` | Same |
| Pinch Point Wall Marking | Wall | `wall_marking_symbol_pinch` | Same |
| Production Wall Marking | Wall | `wall_marking_symbol_production` | Same |
| Radiation Wall Marking 1 | Wall | `wall_marking_symbol_radiation` | Same |
| Radiation Wall Marking 2 | Wall | `wall_marking_symbol_radiation_2` | Same |
| Storage Wall Marking | Wall | `wall_marking_symbol_storage` | Same |
| Warning Wall Marking | Wall | `wall_marking_warning_danger` | Same |
| Arrow Left Wall Marking | Wall | `wall_marking_arrowleft` | Same |
| Arrow Right Wall Marking | Wall | `wall_marking_arrowright` | Same |
| Hazardline left corner Marking | Wall | `wall_marking_hazardline_left` | Same |
| Hazardline right corner Wall Marking | Wall | `wall_marking_hazardline_right` | Same |
| Hazard Diamond Wall Marking | Wall | `wall_marking_hazard_diamond` | Same |
| EU Wall Marking | Wall | `wall_marking_voltage_eu` | Same |
| Extreme Voltage Wall Marking | Wall | `wall_marking_voltage_ev` | Same |
| Forge Energy Wall Marking | Wall | `wall_marking_voltage_fe` | Same |
| High Voltage Wall Marking | Wall | `wall_marking_voltage_hv` | Same |
| Insane Voltage Wall Marking | Wall | `wall_marking_voltage_iv` | Same |
| Ludicrous Voltage Wall Marking | Wall | `wall_marking_voltage_luv` | Same |
| Low Voltage Wall Marking | Wall | `wall_marking_voltage_lv` | Same |
| MAX Voltage Wall Marking | Wall | `wall_marking_voltage_max` | Same |
| Medium Voltage Wall Marking | Wall | `wall_marking_voltage_mv` | Same |
| Per Tick Wall Marking | Wall | `wall_marking_voltage_pert` | Same |
| Redstone Flux Wall Marking | Wall | `wall_marking_voltage_rf` | Same |
| UEV Voltage Wall Marking | Wall | `wall_marking_voltage_uev` | Same |
| UHV Voltage Wall Marking | Wall | `wall_marking_voltage_uhv` | Same |
| UIV Voltage Wall Marking | Wall | `wall_marking_voltage_uiv` | Same |
| UMV Voltage Wall Marking | Wall | `wall_marking_voltage_umv` | Same |
| UV Voltage Wall Marking | Wall | `wall_marking_voltage_uv` | Same |
| UXV Voltage Wall Marking | Wall | `wall_marking_voltage_uxv` | Same |
| Zero Point Module Voltage Wall Marking | Wall | `wall_marking_voltage_zpm` | Same |
| Letter A Wall Marking | Wall | `wall_marking_letter_a` | Same |
| Letter B Wall Marking | Wall | `wall_marking_letter_b` | Same |
| Letter C Wall Marking | Wall | `wall_marking_letter_c` | Same |
| Letter D Wall Marking | Wall | `wall_marking_letter_d` | Same |
| Letter E Wall Marking | Wall | `wall_marking_letter_e` | Same |
| Letter F Wall Marking | Wall | `wall_marking_letter_f` | Same |
| Letter G Wall Marking | Wall | `wall_marking_letter_g` | Same |
| Letter H Wall Marking | Wall | `wall_marking_letter_h` | Same |
| Letter I Wall Marking | Wall | `wall_marking_letter_i` | Same |
| Letter J Wall Marking | Wall | `wall_marking_letter_j` | Same |
| Letter K Wall Marking | Wall | `wall_marking_letter_k` | Same |
| Letter L Wall Marking | Wall | `wall_marking_letter_l` | Same |
| Letter M Wall Marking | Wall | `wall_marking_letter_m` | Same |
| Letter N Wall Marking | Wall | `wall_marking_letter_n` | Same |
| Letter O Wall Marking | Wall | `wall_marking_letter_o` | Same |
| Letter P Wall Marking | Wall | `wall_marking_letter_p` | Same |
| Letter Q Wall Marking | Wall | `wall_marking_letter_q` | Same |
| Letter R Wall Marking | Wall | `wall_marking_letter_r` | Same |
| Letter S Wall Marking | Wall | `wall_marking_letter_s` | Same |
| Letter T Wall Marking | Wall | `wall_marking_letter_t` | Same |
| Letter U Wall Marking | Wall | `wall_marking_letter_u` | Same |
| Letter V Wall Marking | Wall | `wall_marking_letter_v` | Same |
| Letter W Wall Marking | Wall | `wall_marking_letter_w` | Same |
| Letter X Wall Marking | Wall | `wall_marking_letter_x` | Same |
| Letter Y Wall Marking | Wall | `wall_marking_letter_y` | Same |
| Letter Z Wall Marking | Wall | `wall_marking_letter_z` | Same |
