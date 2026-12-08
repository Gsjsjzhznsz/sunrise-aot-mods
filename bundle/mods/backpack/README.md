# Backpack for Sunrise

![Backpack mod icon](icon.png)

Backpacks for [Sunrise](https://playsunrise.net) (Minecraft Java 26.3): three sizes, sixteen colours, workbench
backpacks that craft from what they hold, an ender backpack, and a worn backpack with auto-pickup.

A port of [Backpack](https://github.com/GTNewHorizons/Minecraft-Backpack-Mod) by Eydamos, in the fork GT: New
Horizons maintains (1.7.10, version 2.6.18-GTNH), licensed LGPL-3.0 like the original. See `LICENSE` and `NOTICE`.

## In-game screenshots

Captured on the Backpack 2.6.18 alpha candidate running Sunrise Dev `814d486`.

The intelligent workbench's `s` save and `c` clear shortcuts failed in testing. The whole-engine comparisons exceeded the 0.1 ms targets on both the client and server. See [release notes](RELEASE-NOTES.md) for measurements and [test results](STATUS.md) for the workload.

![A 36-slot backpack open with diamonds, ingots and supplies along the top row](page/backpack.png)
![A Big Purple Backpack open with a 90-slot storage grid](page/big_backpack.png)
![A Workbench Backpack crafting four sticks from its stored oak planks](page/workbench.png)
![The player inventory with a tab for the worn red backpack](page/tabs.png)
![A player wearing a Big Red Backpack in the Pale Garden](page/worn.png)

## How it plays

- **Backpacks** hold 36, 63 or 90 slots (Backpack, Middle Backpack, Big Backpack). Right-click to open; sneak and
  right-click to give one a name. A backpack can't go inside a backpack.
- **Upgrade** a Backpack or Middle Backpack by surrounding it with eight Tanned Leather; **recolour** any backpack
  by crafting it with a dye (Leather or Tanned Leather takes the colour off). Both keep what it holds.
- **Workbench Backpack** (9 or 18 slots): put a pattern in its 3x3 grid (clicks copy, the cursor keeps its item),
  then take the result. The ingredients come from the backpack's own slots. Craft it with a Book and Quill to make
  it intelligent. The recipe tools still have the shortcut failures described above.
- **Ender Backpack** opens your ender chest. As in GT: New Horizons it has no recipe.
- **Worn backpack**: sneak and press *Open Backpack* (unbound by default, category *Backpacks*) for the backpack
  slot; the key alone opens the worn backpack, and the inventory gets a tab for it. The worn backpack shows on your
  back and drops when you die (unless the world keeps inventories). Mark up to nine items in the backpack slot window
  and those go into the worn backpack when you pick them up.
- Bound Leather (leather and string) smelts into Tanned Leather.
- Contents are kept in the world folder (`backpacks/`), under each backpack's own ID.
- With the optional `guideme` library, W over a backpack opens its guide page.

## Layout

- `tools/make_content.py <clone of the original>` writes the items, models, textures, sounds, language files,
  recipes, menus and creative tab from the original's resources; `tools/make_guide.py` writes the W guide.
- `src/backpack.rs`: the windows on the server (open, close, crafting, the backpack slot, pickup, death);
  `src/store.rs`: the save files; `src/client.rs`: the key, tabs, rename window, worn model and tooltips;
  `src/screens.rs`: the window layouts and drawing; `src/recipes.rs`: the upgrade, recolour and intelligent recipes.
- `tests/ingame.sh`: the in-game test, run through a game's control socket.

Build with `cargo sunrise-mod build`.
