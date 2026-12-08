# Release notes

## 3.3.8-alpha.1

First public alpha for [Sunrise Dev 814d486](https://github.com/sunrise-org/sunrise/releases/tag/dev-2026-12-02-814d486), based on the gameplay-tested source at `628b3430df87ec4c2ece0f446a13a95636edaa91`. The Blood Altar crafted a Blank Slate, orb binding and Soul Network LP survived a restart, Full Spring paused and resumed with redstone, and item routing and the Alchemical Reaction Chamber worked across a reload.

### Bloodstone comparator

The comparator stayed unpowered with bloodstone under the Blood Altar in both tested orientations, even after the bound orb and its LP were confirmed after reload. The Divination Sigil readout is available for checking LP. This is an open alpha issue.

### Frame and tick cost

In two paired 20-second runs with 18 ticking Blood Magic blocks, the alpha source added about 0.104 ms of client CPU time per frame and 0.160 ms of server block-entity work per tick. The same-build cleared scene put the server increase at 0.154 ms/tick. These measurements exceeded the 0.1 ms targets. The active-play capture had an 8.44 ms CPU frame, which could not be attributed to Blood Magic. The public baseline and native candidate also differed in their loaded built-in content.

The Windows test client launched after matching public Dev built-in folders were restored in a private copy of the launcher output. The candidate DLL hash matched before and after the restore.

### Feature gaps

Demon dungeon and meteor generation, several rituals, Routing's composite filter and beams, the Living Armour trainer and some upgrades, the HUD editor, throwing daggers, mimic blocks, dungeon keys, and anointed charges remain incomplete. The Lava Crystal has no furnace fuel integration. JEI integration and `/bloodmagic` commands are open. Configuration uses the compiled defaults.

The port uses the existing Sunrise life essence block ID, `bloodmagic:life_essence_fluid`. The alpha keeps the gameplay-tested implementation of the Divination chat and Suppression timer.

Port by Joeypc6. Original by [WayofTime and contributors](https://github.com/WayofTime/BloodMagic), under [CC BY 4.0](LICENSE). See [NOTICE](NOTICE) for attribution and changes.
