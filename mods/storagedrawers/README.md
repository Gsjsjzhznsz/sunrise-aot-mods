# Storage Drawers for Sunrise

Compartmental storage for [Sunrise](https://playsunrise.net): drawers that hold many stacks of one item each,
compacting drawers that convert between blocks, ingots and nuggets, a controller that feeds a whole wall of drawers,
trim, framed drawers made at the framing table, and upgrades and keys.

A 1:1 port of the GTNH Team's 1.7.10 fork of Storage Drawers (originally by Justin Aquadro) to Sunrise's native mod
API, written in Rust.

## First public alpha

`v2.3.0-alpha.1` targets Sunrise Dev `dev-2026-12-02-814d486` (Minecraft 26.3).
[Download the alpha](https://github.com/Joeypc6/StorageDrawers-Sunrise/releases/tag/v2.3.0-alpha.1) ·
[Project gallery](https://joeypc6.github.io/StorageDrawers-Sunrise/) ·
[Release notes](RELEASE-NOTES.md)

Ordinary upgrade clicks work. Dragging across multiple native menu slots does
not distribute the stack on this Dev. The combined GuideME build is unverified
after launcher output verification rejected it. The matched 32-drawer tests
measured roughly +0.115 ms of client CPU time per frame and +0.132 ms per
server tick in the block-entity pass with four active hoppers.
[Sunrise #8000](https://github.com/sunrise-org/sunrise/issues/8000) · [Measurements](STATUS.md)

## In-game screenshots

Captured on the Windows-tested alpha candidate running Sunrise Dev `814d486`.

![Storage Drawers Upgrades panel with five slots and an installed iron upgrade](page/upgrades.png)

![Framing Table panel with slots for the drawer and three framing materials](page/framing-table.png)

## Content
- Drawers in six woods: full 1x1, 1x2, 2x2 and half-depth 1x2, 2x2 (32, 16, 8, 8 and 4 stacks per slot).
- Compacting drawer, drawer controller, controller slave, trim, framing table, framed drawers and framed trim.
- Storage upgrades (iron to tanzanite, x2 to x34), status, void, creative storage and vending, redstone (combined,
  max, min) and downgrade upgrades; drawer key (lock), shroud, quantify and personal keys; packing tape.
- Hoppers and pipes reach every drawer, directly or through the controller and its slaves.
- The optional W guide provides pages for every block and item through GuideME.

## Using drawers
- Right-click the front to put in what you hold; right-click twice quickly to put in every matching stack you carry.
- Left-click the front to take one item; sneak and left-click to take a stack.
- Sneak and right-click with an empty hand to open the drawer's upgrade screen.

## Licence and credits
LGPL-3.0-or-later (see LICENSE and NOTICE). Sunrise port by Joeypc6. Storage Drawers by Justin Aquadro (jaquadro);
1.7.10 fork maintained by the GTNH Team. Textures and translations are the original mod's.
