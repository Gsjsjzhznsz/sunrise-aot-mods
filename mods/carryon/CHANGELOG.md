# Changelog

## 0.6.0

Carry On for Sunrise is now maintained by Joeypc6, after arismoko. Built for Sunrise Dev 814d486.

### Added

- Events for other mods in `carryon::api`: `BlockPickupEvent` and `EntityPickupEvent` (refuse a pickup, or allow it), `BlockCaptureEvent`, `EntityCaptureEvent`, `BlockReleasedEvent` and `EntityReleasedEvent`.
- Pickup settings for what a server allows: block entities, plain blocks, animals (all, tamed only, none), hostile mobs and other mobs. The defaults behave as 0.5.7 did.
- `/carryon reload` (operators) rereads the settings and lists without a restart.

### Changed

- `forbidden_entities.txt` now beats everything, including babies with `allow_babies` and pickup scripts.
- `allowed_entities.txt` now also works with the whitelist off: its entries can be picked up when their category is off.
- Plain blocks use the setting that was "Carry any block, not just block entities"; hostile mobs keep their setting. Saved values carry over.

Players still can't be picked up ([sunrise-org/sunrise#5276](https://github.com/sunrise-org/sunrise/issues/5276)).
