# Backpack 2.6.18 alpha

The first public alpha of Backpack for Sunrise includes three backpack sizes, sixteen colours, the Workbench and Ender Backpacks, and a worn backpack with item filters.

Use Sunrise Dev `dev-2026-12-02-814d486` for Minecraft 26.3. The download is the native `.smod` used for testing. Sunrise builds its source when you install it.

## Known issues

- On an intelligent Workbench Backpack, `s` failed to save a recipe and `c` failed to clear the crafting grid. Ordinary workbench crafting passed.
- The original configuration screen and recipe-viewer transfer are still missing.
- On a Core i9-10850K and RTX 5070 Ti, whole-engine comparisons across idle, inventory and pickup workloads were **0.152–0.297 ms slower on the client** and **0.414–0.508 ms slower per server tick**, above the 0.1 ms targets. The scoped Backpack meter averaged 0.0174 ms/frame and 0.0053 ms/tick. It measured a maximum slice of 0.300 ms. The whole-engine differences could not be isolated to Backpack.

The tested package passed 39 of 41 gameplay checks and the save/reload check. It stored all 40 marked cobblestone in the worn backpack and left the 24 unmarked dirt in the player inventory. The Linux SDK checks and all eight unit tests passed.

Licensed LGPL-3.0. The [upstream Backpack mod](https://github.com/GTNewHorizons/Minecraft-Backpack-Mod) is by Eydamos and is maintained by GT: New Horizons.
