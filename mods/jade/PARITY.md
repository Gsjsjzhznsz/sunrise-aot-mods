# Parity audit: Jade

Audited 2026-12-05. Original: Jade 26.3.5 (Snownee).

**Parity: 91% (43 of 47 rows are Same).**

Same 43, Engine-blocked 4, N/A 1.

Parity is the number of Same rows divided by all rows except N/A ones, rounded to a whole number. A row is N/A only when the part of Java Jade it covers cannot exist on Sunrise (an integration with a mod that has no Sunrise version); N/A rows are listed but not counted. A row without test or in-game evidence is Untested and does not count as Same.

"Same" means the code follows the decompiled Jade logic and an in-game test passed. Rows tested on Dev 814d486 name their PC test (scripted on the Windows PC, the game offscreen at 1280x720, the scripts in the maintainer's test folder); the other Same rows passed on an earlier Sunrise build (the fork build and Dev builds before 814d486). Builds on the Linux VM and unit tests (29) back the code but never count as in-game evidence.

| Area | Feature | Status | Notes |
|---|---|---|---|
| Overlay | Block: name, icon, mod name, harvest tool | Same | In-game test (earlier build). |
| Overlay | Breaking progress | Same | PC test on Dev 814d486 (t_keys, break_mid.png): the line along the box's bottom fills while an oak log is mined by hand in survival. |
| Overlay | Fluid and cauldron lines | Same | In-game test (earlier build). |
| Overlay | Redstone and crop lines | Same | In-game test (earlier build). |
| Overlay | Furnace lines (input, fuel, arrow, output) | Same | In-game test (earlier build). |
| Overlay | Container contents | Same | In-game test; locked double chests hide contents from either side (checked on Dev 814d486, 15 unit tests). |
| Overlay | Energy lines for machines | Same | Screenshot on the page shows an Iron Furnaces furnace's energy. |
| Overlay | Status effects, mob hearts, entity details (horse markings, fox, armadillo, copper golem, wither) | Same | PC tests on Dev 814d486 (t_b1, t_keys): horse hearts, jump height and speed; cow with Speed II and Regeneration and their times; villager profession and level; fox, copper golem and wolf hearts; armadillo's next scute time. A wolf whose owner has no known name shows no owner line, as Java's AnimalOwnerProvider. The wither was not summoned. |
| Overlay | Entity overlay on a server that has Jade | Same | In-game test (earlier build). |
| Overlay | Entity overlay on a server without Jade | Engine-blocked | The client cannot read an entity's type, item, pose or synced data: [sunrise-org/sunrise#4741](https://github.com/sunrise-org/sunrise/issues/4741), [sunrise-org/sunrise#5321](https://github.com/sunrise-org/sunrise/issues/5321), [sunrise-org/sunrise#5498](https://github.com/sunrise-org/sunrise/issues/5498). |
| Overlay | Dropped item: the server's pick | Same | In-game test (earlier build). |
| Overlay | Dropped item: its own tooltip lines | Engine-blocked | Waits on [sunrise-org/sunrise#5332](https://github.com/sunrise-org/sunrise/issues/5332). |
| Overlay | Block displays and item displays | Same | In-game test (earlier build). |
| Overlay | Campfire cook time over the item | Same | PC test on Dev 814d486 (t_b2, t_cfg): each cooking item with its time left drawn where its count goes (ItemView.amountText), after the block properties at ItemStorageProvider's priority 1000. |
| Overlay | Fire ignite and burn odds lines | Same | PC test on Dev 814d486 (t_b1): oak planks show Ignite odds 5 and Burn odds 20; stone shows neither. |
| Overlay | Narrator: Narrate key | Engine-blocked | Stays silent while the Narrator option is "Chat only": [sunrise-org/sunrise#5496](https://github.com/sunrise-org/sunrise/issues/5496). |
| Options | Lite mode, ignore lists, scale, opacity, fade | Same | PC tests on Dev 814d486 (t_b4, t_b6, t_b12): lite shows a chest's items only while Shift is held; an ignored block (hide-blocks.json) shows no box; scale 1.5 draws it larger; the background at opacity 0 / 30 / 100 measures 138 / 103 / 19 over the same sky (0.7·138 + 0.3·19 = 102). Overlay Animation follows OverlayRenderer and BoxElementImpl.updateRect: show/hide alpha 0.6 a tick, the last box kept for the Disappearing Delay (`disappearing_delay` in jade.json, ticks) and faded out, the rectangle chasing a new size over 75 ms. With a 40-tick delay the box stays 10 ticks after looking away and is gone by 70; with none it is gone within 10. The fade itself (under 0.1 s) is too short for a screenshot. |
| Options | Overlay position screen (Adjust...) | Same | In-game test (earlier build). |
| Options | Extended reach | Same | In-game test: a chest 9 blocks away, a cow 8 away. |
| Options | Seven themes | Same | In-game test: every theme. |
| Options | Themes from resource packs | Same | PC tests on Dev 814d486 (t_b8, t_b9) with a test resource pack adding `assets/jadetest/jade_themes/redtitle.json`: the Theme button lists "Redtitle", the box takes its frame, and the title takes its palette's title colour (255, 32, 32), the name's own colours stripped as IThemeHelper.title does. |
| Options | Profiles #0 to #3 (presets) | Same | In-game test. |
| Config | Config screens: widgets, search, mod names, Save & Quit and Cancel | Same | PC tests on Dev 814d486 (t_cfg2, t_b3, t_b3b, t_b8): typing "Theme" in the search box leaves the Theme options under Appearance; plugin options sit under each mod's name ("Jade API Demo"); Save & Quit writes the changed Theme to jade.json and goes back to the parent screen; Cancel leaves jade.json as it was. |
| Config | Scrolling list, navigation column and cards in the config screens | Same | PC test on Dev 814d486 (t_cfg2): the options list scrolls, the navigation column jumps to its section, cards carry their icons and the ☰ secondary-options popup opens; Escape goes back one screen and then to the game. |
| Config | Escape closes one screen and a key can be unbound | Same | PC tests on Dev 814d486 (t_cfg2, t_b5): Escape goes back one screen and then to the game; in Key Binds, Open Config rebound to Keypad 7 works after Save & Quit, and Escape while the button listens unbinds it (Keypad 7 then does nothing) without closing the screen. |
| Config | Other mods' options in the config screens | Same | PC tests on Dev 814d486 with a demo mod (t_cfg2, t_b5, t_b7b): its on/off switch, cycle (Alpha), slider (3) and text box ("hello") in its own section; an empty text is refused (Save & Quit stays on the screen and writes nothing), and "ok7" is saved as `plugin_jadedemo.note`. |
| Config | Open Config Folder (the ☰ beside Display Blocks and Display Entities) | Same | PC test on Dev 814d486 (t_b8): the ☰ beside Display Blocks opens a file window on config/jade (closed again by the test). |
| Keys | Open Config, Show Overlay, Toggle Fluid, Show Details, Use Profile #0 to #3 (Show Recipes, Show Uses and Narrate have their own rows) | Same | PC tests on Dev 814d486 (t_keys, t_b5, t_b7): Show Overlay toggles with its toast, Toggle Fluid, Show Details while held, Open Config opens the screen; Use Profile #1 bound to Keypad 8 in Controls › Key Binds says "Jade profile #1" (profiles on). |
| Commands | /jadec config | Same | In-game test. |
| Commands | /jadec pin (interactive pin screen) | Same | PC test on Dev 814d486 (t_b8): `/jadec pin` on a chest opens the pin screen, Ctrl+C puts the box's text ("Chest. Minecraft") on the clipboard, Escape closes it. The test put the user's clipboard back. |
| Commands | /jadec handlers, use_profile, generate_server_overrides | Same | PC test on Dev 814d486 (t_b1): "Dumped successfully", "Jade profile #1", "Jade profile #0" and "Generated override file: config/jade/server-plugin-overrides.json" in chat. |
| Commands | /jade show and hide (operators) | Same | In-game test, including the host's hide reaching a guest. |
| Commands | Game rule jade:max_position_deviation | Same | In-game test. |
| Multiplayer | Server answers only for blocks and entities in reach, with request size and rate caps | Same | Multiplayer attack test (earlier build). |
| Multiplayer | Command blocks' commands and loot tables for operators only; guests' options only narrow | Same | Multiplayer attack test. |
| Provider API | Main provider calls for other mods | Same | PC tests on Dev 814d486 with a demo mod built against this crate (t_api, t_b3): client lines at HEAD and TAIL, a server provider's lines with its own options, a progress bar (registerProgress), an extra block on the harvest registry. |
| Provider API | Provider priorities | Same | PC test on Dev 814d486 (t_api): the demo's server provider at priority 500 sits between Jade's providers, and `sort-order.json` moves the TAIL and server lines up as in Java. |
| Provider API | Render, ray-trace and tooltip callbacks | Same | PC tests on Dev 814d486 (t_api, t_b3): before-collect drops the box on bedrock, ray-trace shows a diamond block as Block of Gold with its icon, before-render skips obsidian, after-render draws the demo's stripe, and the collected callback sees the lines. |
| Provider API | Custom config types | Same | PC tests on Dev 814d486 with a demo mod (t_cfg2, t_b7b): `register_option_cycle`, `_slider` and `_text` show as a cycle button, a slider and a validated text box, and their values reach the demo's server lines. |
| Provider API | Harvest tool registry | Same | PC test on Dev 814d486 in survival (t_b3): iron shows the stone-tier pickaxe and stone the wooden one, each with the demo's registered stick-tier tool and the red ✗ for a bare hand; hidden in creative by default, as Java's harvest_tool_creative. |
| Integration | Recipe lookup through JEI (Show Recipes, Show Uses) | Engine-blocked | JEICompat calls the built-in JEI's `open_focus` behind the optional `jei` dependency, but the native build never turns that feature on for a built-in library: [sunrise-org/sunrise#8081](https://github.com/sunrise-org/sunrise/issues/8081). Goes away with a Dev without the built-in JEI and standalone JEI installed. |
| Integration | Mod list config entry (ModMenu in Java; Options › Mods › Config on Sunrise) | Same | PC test on Dev 814d486 (t_b5): Options › Mods, Jade selected, Config opens Jade's config screen. |
| Integration | Polydex and RRV compatibility | N/A | Neither mod exists on Sunrise; excluded from the count. |
| Integration | Debug plugin | Same | PC test on Dev 814d486 (t_b2): registry name right under the title (-9900), block states (-4500), block properties (0), and the special IDs (BlockEntity, POI) on stairs, a chest, a composter and a campfire. Each provider's lines sit at its Java priority. |
| Integration | Progress bars from other mods (registerProgress) | Same | PC test on Dev 814d486 with a demo mod (t_api): the demo's progress bar at 42% with its "Demo 42%" text. |
| Text | Plural and gender forms in translations | Same | ICU `select` picks the case named by the name class from the language's `jade.metadata` (JadeLanguages.getNameClass, java.util.regex via the regex crate). PC test on Dev 814d486 in fr_fr (t_fr): "Trappe en chêne ouverte", "Lanterne engorgée"; unit tests on the shipped fr_fr patterns. |
| Text | Right-to-left layout | Same | JadeLanguages.isRTL from the language's `jade.metadata` (`rtl`, when its `lang` lists the applied language) and TextElementImpl.textLeft (x moves by the element's width less the unscaled text width; in Java only scaled or zero-width text moves). PC test on Dev 814d486 (t_b10) with a resource pack setting `rtl` for en_us: the smaller mod name moves left by a quarter of its width and the harvest ✗ by its whole width; unit test on the metadata. |
| Text | Jade's 15 language files | Same | All 15 files have the same keys and values as Jade 26.3.5's (compared key by key); fr_fr loaded in the PC test (t_fr). |
