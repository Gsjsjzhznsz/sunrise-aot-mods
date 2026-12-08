# Jade for Sunrise

**Sunrise Dev 814d486.** See the [project page](https://joeypc6.github.io/Jade-Sunrise/) for compatibility. Parity with Jade 26.3.5: 91% (43 of 47 rows, each checked in game; see [PARITY.md](PARITY.md)).


<p align="center"><img src="docs/images/icon.png" alt="Jade" width="128"></p>

Jade 26.3.5 (Snownee, [CC BY-NC-SA 4.0](LICENSE)) as a native mod on Sunrise's mod API. It uses hooks only, with no
`[native.*]` rows. It shows what you are looking at: the block, fluid or entity, its mod, its harvest tool, and what's
inside. The code is a rewrite of Jade's logic on Sunrise's API, checked against the decompiled jar. Jade's language
files, GUI sprites and themes are included unchanged. This is an unofficial port: see `NOTICE` for credits.

- **Mod id:** `jade`. The version is in `sunrise-mod.toml`.
- **Game build:** pinned to Sunrise `main` commit `1427a62e9c59` (`sunrise-mod.toml`), Minecraft 26.3. The launcher
  compiles the mod against that build's prebuilt game, so a newer build needs a repinned release.
- **Install:** find Jade in Discover in Sunrise's launcher.
- **Licence:** CC BY-NC-SA 4.0, like Jade itself: free to use and share, not for commercial use, and changes are
  shared under the same licence.

![Jade's overlay on an Iron Furnaces furnace: energy, contents and mod](docs/images/1-overlay.jpg)

## What it does

- **The overlay** for blocks, fluids and entities: title, icon, harvest tool, mod name, breaking progress, containers'
  contents and energy, status effects, and other mods' lines (through the provider API below). Lite mode, extended
  reach, ignore lists, scale, position, opacity and fade, as in Jade.
- **Themes:** Jade's seven, and any a resource pack adds (`assets/<ns>/jade_themes/**.json`).
- **Config screens and profiles:** the four screens (scrolling list, navigation column, cards, Save & Quit and Cancel), search, mod names from the installed mods, the fire ignite and burn odds lines, Open Config Folder, and profiles #0 to #3 (`config/jade/profile-<n>.json`).
- **Keys** (Controls, category Jade): Open Config, Show Overlay, Toggle Fluid, Show Recipes, Show Uses, Narrate, Show
  Details, Use Profile #0 to #3.
- **Commands:** `/jadec config | pin | handlers | use_profile <n> | generate_server_overrides` (client),
  `/jade show|hide` (operators), and the game rule `jade:max_position_deviation`.
- **Multiplayer safety:** the server answers only for blocks and entities in the player's level and reach, caps the
  size and rate of requests, keeps command blocks' commands and loot tables to operators, and shows a locked container
  as locked.

## Differences from the original

Each of these waits on a piece of Sunrise's mod API, filed on Sunrise:

- **Entities on a server without Jade.** The client can't read an entity's type, item, pose or synced data yet, so on
  a server without Jade an entity shows no overlay (sunrise-org/sunrise#4741, #5321, #5498). With Jade on the server,
  every line shows.
- **Dropped items' tooltip lines.** The item's own tooltip lines aren't shown under a dropped item
  (sunrise-org/sunrise#5332).
- **Narrator.** Narrate stays silent while the Narrator option is "Chat only"; Jade speaks then (sunrise-org/sunrise#5496).

These are not done yet in the port itself:

- **Provider API.** Other mods get Jade's main provider calls, but not provider priorities, the render, ray-trace and
  tooltip callbacks or the harvest tool registry.
- **Pin.** `/jadec pin`'s screen copies the whole box with Ctrl+C, not the element under the pointer, and its elements
  don't take clicks.
- **Smaller things:**
  - a campfire's cook time is shown as text, not over the item;
  - plural and gender forms in translations always take "other", and right-to-left layout isn't supported;
  - the REI, Polydex and Tech Reborn energy compatibility and the debug plugin aren't ported. Recipe lookup works
    through JEI.

## For other mods

Jade's provider API is in `src/api.rs`: a mod adds lines for its own blocks and entities.

## Build

`cargo sunrise-mod build` in this folder makes `target/sunrise-mod/jade.smod`.
