# Changelog

## 15.4.16

Pinned to Sunrise Dev 2026-12-02 (`814d486`).

New and changed:

- The cable bus is one `ae2:cable_bus` block, as in Java, with its own shapes and light; worlds saved with the
  older helper blocks are converted as their chunks load.
- Wireless terminals, portable cells, the network tool's toolbox and the cutting knife open real item menus.
- Craft amount, the crafting plan, priority and terminal settings open as screens of their own over the terminal,
  and stay open when a craft can't start.
- Fluids in screens are drawn from the game's fluid sprites.
- Meteorites are placed during world generation.
- The developer items and the test commands are included (behind `unsupportedDeveloperTools`).
- Placement preview (`showPlacementPreview`): holding a part or facade shows where it will go.
- A part or facade used on the block beside a cable bus goes onto that bus, as in Java.
- Cables can't be placed into a spot where an entity stands.
- `/ae2 spatial` lists plots with clickable teleports, as in Java.
- Wireless terminals and portable cells keep each upgrade card in its slot.
- Built against Sunrise's built-in JEI; on Dev 814d486 the JEI integration isn't active yet
  ([sunrise#8081](https://github.com/sunrise-org/sunrise/issues/8081)).
- Parity audit in `PARITY.md`.

Performance:

- Idle devices sleep until they have work (Java AE2's tick rates); energy cells and sky stone chests have no server
  ticker, as in Java.
- Networks are walked again only when they change; grid capacity is cached.
- The cable bus keeps its drawing between changes.

Closer to Java AE2 15.4.12:

- The annihilation plane keeps its enchantments (and its name) when it is broken or dismantled.
- The formation plane uses items as Java's fake player does: seeds, carrots, redstone and string are planted or
  placed, blocks take their facing and keep their components, and an item that places nothing is no longer thrown.
  It replaces whatever the game calls replaceable, throws at most a stack's maximum, and counts every entity within
  8 blocks for its entity limit.
- Terminals fill and empty any fluid container on the cursor (mod tanks, cells and buckets), not only buckets.
- Planes pick up and place fluids as a bucket does: waterlogged blocks, bubble columns and mod fluids.
- "Sync with JEI search" works both ways, and "Clear JEI search on open" clears JEI's search.
- The terminal style is saved; `terminalMargin`, `useTerminalUseLargeFont` and `useColoredCraftingStatus` are
  honoured.
- Crafting CPUs take the name of a renamed crafting block; the crafting screens use AE2's translated lines.
- Spatial pylons light up while powered, as in Java.
- Removed two workarounds the pinned build no longer needs.
