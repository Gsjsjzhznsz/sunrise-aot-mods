# Storage Drawers 2.3.0-alpha.1

The first public alpha brings item drawers, compacting drawers, network
controllers, framing, and upgrades to Sunrise Dev `dev-2026-12-02-814d486`
for Minecraft 26.3. Install the native `.smod` through the Sunrise launcher.

## Known limits

- Clicking moves upgrades normally. Quick-craft drag across multiple native
  slots fails on this Dev. [Sunrise #8000](https://github.com/sunrise-org/sunrise/issues/8000)
- The optional GuideME integration is unverified. The combined build compiled,
  then the launcher rejected the linked output before the game started.
- Framed drawers display their materials when placed. The inventory item
  uses the plain frame. [Sunrise #5951](https://github.com/sunrise-org/sunrise/issues/5951)
- Quantify counts stay visible at full strength. This port omits legacy
  ore-dictionary item conversion, add-on wood packs, and 1.7.10 integrations.

## Measurements

Matched Windows runs on a Core i9-10850K and RTX 5070 Ti used 32 filled drawers,
2240 × 1260 rendered resolution, render and simulation distance 8, and natural
spawning disabled in both worlds. Each value is the difference from the control.

| Workload | Client CPU per frame | Server wall time per tick | Server block-entity pass per tick |
|---|---:|---:|---:|
| Idle | +0.115 ms | +0.111 ms | +0.001 ms |
| Walking past drawers and four active hoppers | +0.115 ms | +0.257 ms | +0.132 ms |

Client CPU time and active hopper processing exceed the 0.1 ms budget.
The client retained the drawer-front icons, counts, and status indicators
throughout the test. Whole-tick figures include other engine and world work.
[Workloads and captures](STATUS.md)

The Windows-tested candidate passed 29 of 30 gameplay checks, with the
drag issue above as the remaining failure. The Upgrades and Framing Table
panels rendered correctly, and a separate restart preserved drawer contents.

Storage Drawers for Sunrise is licensed LGPL-3.0-or-later. Port by Joeypc6,
based on Storage Drawers by Justin Aquadro and the GTNH Team.
[Upstream mod](https://github.com/GTNewHorizons/StorageDrawers) · [Credits](NOTICE)
