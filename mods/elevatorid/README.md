# Elevator for Sunrise

![Elevator mod icon](docs/site/icon.png)

![Coloured, directional and camouflaged elevators on a stone platform](docs/site/1-elevators.jpg)

Elevator 1.16.6 (VsnGamer, MIT) as a native [Sunrise](https://playsunrise.net) mod (Minecraft Java 26.3): Hooks and
Parts only, no mixins and no `[[inject]]`. It moved from the Horizon port (`Joeypc6/Elevator-Horizon`, then the
arismoko/horizon fork) on 2026-11-26. Its logic was checked against the decompiled 1.16.6 jar
and the Horizon port.
The textures, models, sounds, recipes and language files are the original mod's.

## Release compatibility

- `v1.16.12` targets Sunrise Dev `814d486`. Its parity audit (`PARITY.md`) finds 49 of 54 features the same as Java
  (91%), from scripted in-game tests on Windows.
- `v1.16.11` targets Sunrise Dev `ba1f24e`.
- GuideME (`^0.1`) is optional: it draws the W guide and the `/elevatorid` commands menu.

## Layout

- `sunrise-mod.toml`, `Cargo.toml`, `src/`: the mod.
  - `lib.rs`: hooks and Parts (the elevator block and block entity, the options menu), the teleport payload.
  - `logic.rs`: `ElevatorBlockBase`, `ElevatorBlockEntityBase`, `ElevatorHandler`, `TeleportPacket`: camouflage
    (state, shapes, light, signal), riding, the options' buttons.
  - `camo.rs`: `ElevatorBakedModel`, `ColorCamoElevator`: drawing the camouflage and its particles.
  - `screen.rs`: `ElevatorScreen` (the options), drawn and clicked on the client.
  - `config.rs`: `config/elevatorid-common.toml`, the Java mod's keys. `commands_menu.rs`: `/elevatorid`.
- `assets/`, `data/` (content under `data/elevatorid/sunrise/`): generated from the jar by
  `tools/make_fork_content.py` (with `make_content.py`, `guide_index.py` and `commands-menu/`). The guide's German and
  Spanish pages (`assets/elevatorid/ae2guide/_de_de`, `_es_es`) are written by hand and kept by the generator.

## Build and test

`cargo sunrise-mod check` compiles against the pinned SDK (fetched into `.sunrise/sdk`), `cargo test --lib` runs the
unit tests, `cargo sunrise-mod build` packs `target/sunrise-mod/elevatorid.smod`.

## How it maps onto Sunrise

- **Riding.** The client sees a jump or sneak press over an elevator (`client_tick_post`) and sends the typed
  `elevatorid:teleport` payload with its origin and direction only. The server checks the player (alive, not a
  spectator, within `activationRange` of the origin, an elevator with room on top), finds the destination itself (the
  next elevator within `range`, the same colour with `sameColor`), charges XP and teleports.
- **Camouflage.** The block entity keeps `held_id` as the Java mod saves it. Applying one publishes its outline and
  collision on the block entity (`BlockEntityRef::set_shapes`, the block declares `shapes_from_block_entity`), sets the
  `light` property to the state's own emission and the signal for a redstone block. The held block's state is the
  game's placement rule (`LevelRef::state_for_placement`). It is drawn by the block entity renderer
  (`DrawContext::block`). It is fitted to its neighbours when applied and when one changes
  (`LevelRef::update_from_neighbour_shapes`).
- **Options.** The menu's screen (`register_menu_screen`) sends button ids; the server's `menu_button` changes the
  block (directional, arrow, facing, remove camouflage).

## Differences from the Java mod

- The camouflage is drawn by the block entity renderer, not baked into the chunk mesh: no ambient occlusion and no
  face culling against neighbours. Grass and the leaves of the seven tinted trees take the biome's colour; other
  tinted blocks keep their default one.
- Sprint and landing particles over a camouflage appear one tick late.
- A camouflage follows its neighbours (`updateShape`: a fence camouflage connects) one tick after they change, not in
  the same update: the `update_shape` hook's level is read-only, so the block entity's tick fits it
  (`LevelRef::update_from_neighbour_shapes`).
- Whether mobs may spawn on a camouflage reads `BlockStates::is_valid_spawn` for the mob's type (sunrise#6312).

## Authors

Joeypc6 (the Sunrise port), VsnGamer (Elevator).

## Licence

MIT, as the original. See `LICENSE` and `NOTICE`.
