# <img src="icon.png" alt="" width="48" height="48" align="top"> Carry On for Sunrise

Hold the carry key and right-click with empty hands to pick up chests, other block entities and small mobs, and carry them.

A port of [Carry On](https://github.com/Tschipp/CarryOn) by Tschipp, Purplicious_Cow and cy4n to [Sunrise](https://playsunrise.net) (Minecraft Java 26.3), written in Rust on Sunrise's mod API. Maintained by Joeypc6 after arismoko.

| Carrying a chest | Carrying a wolf |
| --- | --- |
| ![A player carrying a chest](page/carry-chest.jpg) | ![A carried wolf shown above the hotbar](page/carry-mob.jpg) |

## What it does

- Hold the carry key (left shift unless you rebind it in Controls) and right-click a chest, furnace or any other block entity with both hands empty to pick it up with its contents; right-click a block face to set it down, placed as the game would place it: facing the way you look, chests standing alone, water kept.
- Pick up animals and other small mobs the same way and set them down, or stack them on another mob.
- Carrying slows you by weight: heavier block entities and bigger mobs slow you more.
- You can't break, hit or switch items while carrying; if you die without keepInventory, what you carried is set down where you died.
- Others see what you carry: both arms held forward, blocks in your hands, mobs over your head as their spawn egg.
- Settings (Options > Mods) hold the original's switches and numbers: reach (scaled by your reach attribute), mob size limits (relative to your scale), slowness multipliers and heavy options, stack limit, baby pickup, hostile mobs, any-block pickup, unbreakable blocks, hitting while carrying, setting down when hit, the whitelist switches and whether carried blocks face you.
- The lists are text files in `config/carryon/` (forbidden and allowed blocks and mobs, forbidden and allowed stacking, placement state exceptions), written with the original's defaults on first run; entries are ids, ids with `*`, or `#tags`.
- Pickup scripts: with "Use pickup scripts" on, data packs can add `carryon/scripts/*.json` files in the original's format to match blocks or mobs, skip checks, require advancements, experience, game modes, scores, places or effects, run commands on pickup, while carrying and on placement, and change how the carried thing is drawn.
- `/carryon debug` shows what you carry, `/carryon clear` drops it from your hands, and operators can `clear` or `place` for chosen players.

## What can be picked up

The server decides, on the mod's settings page under **What can be picked up**. Changes apply at once.

| Setting | Default | Covers |
| --- | --- | --- |
| `pickup_block_entities` | on | Chests, furnaces and other block entities |
| `pickup_all_blocks` | off | Plain blocks |
| `pickup_animals` | all | Animals: `all`, `tamed_only` (yours by vanilla ownership: tamed wolves, cats, parrots, horses...) or `none` |
| `pickup_hostile_mobs` | off | Hostile mobs, for survival players; creative players always can, and size limits skip them too |
| `pickup_other_mobs` | on | Villagers, wandering traders, golems and everything else |

Two lists in `config/carryon/` override the mob switches:

- `forbidden_entities.txt`: never picked up. It beats everything: the switches, the allow list, other mods, pickup scripts and creative mode.
- `allowed_entities.txt`: picked up even when their category is off (with `use_whitelist_entities` on, nothing else is). Size, reach and pet ownership still apply.

After editing a list or a settings file (`sunrise-mods/.sunrise-mod-data/carryon/<setting>`) by hand, an operator runs `/carryon reload`. No restart is needed.

## For other mods

Server-side events in `carryon::api`. With no listener nothing changes. A mod depends on them with `carryon = { version = "^0.6", optional = true }` in its `sunrise-mod.toml`.

- `BlockPickupEvent` (`carryon:block_pickup`): a player may be about to pick up a block. Cancel it to refuse, or set `allow` to skip the whitelist, the block switches and the need for a block entity (the forbidden list, reach, unbreakable and locked blocks and halves of tall blocks still apply). It is posted at the click and again at the pickup, so only decide here.
- `BlockCaptureEvent` (`carryon:block_capture`): the pickup is going ahead and the block's data is not saved yet, so changes made now travel with it.
- `BlockReleasedEvent` (`carryon:block_released`): the block left the player's arms: `Placed`, `Dropped` (death, a hit, `/carryon place`) or `Discarded` (`/carryon clear`, or a drop that could not set it down).
- `EntityPickupEvent` (`carryon:entity_pickup`): a player may be about to pick up a mob. Cancel it to refuse, or set `allow` to skip the category switches and the whitelist (the deny list, reach, size and pet ownership still apply). It is posted at the click and again at the pickup, so only decide here.
- `EntityCaptureEvent` (`carryon:entity_capture`): the pickup is going ahead and the mob's data is not saved yet, so changes made now travel with it.
- `EntityReleasedEvent` (`carryon:entity_released`): the mob left the player's arms: `Placed` on a block, `Stacked` on a mob, `Dropped` (death, a hit, `/carryon place`) or `Discarded` (`/carryon clear`, or a drop that could not summon it).

## Differences from the original

- Players can't be picked up, so there is no player switch ([sunrise-org/sunrise#5276](https://github.com/sunrise-org/sunrise/issues/5276)).
- A script's arm rotations are read but not applied: carrying arms are always held forward.
- Game Stages pickup conditions have no effect, as in the original without Game Stages, and there are no model overrides yet.
- A script naming a mob type matches that type; the original's comparison never matched one.
- The forbidden entity list also stops babies (`allow_babies`) and pickup scripts.
- A carried mob is shown over the hotbar in first person rather than in your arms, and as its spawn egg on other players ([sunrise-org/sunrise#5275](https://github.com/sunrise-org/sunrise/issues/5275)).
- Each side reads its own lists; the server's decide what can be picked up ([sunrise-org/sunrise#1216](https://github.com/sunrise-org/sunrise/issues/1216)).

## Building

With the Sunrise mod tool (`cargo sunrise-mod`, from the Sunrise SDK) and Rust:

```sh
cargo sunrise-mod build    # compiles against the pinned game, packs target/sunrise-mod/carryon.smod
cargo sunrise-mod run      # builds it and starts the game with it
cargo test
```

`sunrise-mod.toml` pins the Sunrise build it is made for (`sunrise`, a game commit). Sunrise builds native mods from source on the player's computer, against the exact game build.

## Licence and credits

Carry On is by Tschipp, Purplicious_Cow and cy4n (https://github.com/Tschipp/CarryOn). This port is distributed under the original's licence, the **GNU LGPL v3.0 only**; `LICENSE` holds the text and `NOTICE` says where the port comes from. No Java code is included: the rules are written anew in Rust.

Ported to Minecraft 26.3 by lavoide ([lavoide/horizon-ports](https://github.com/lavoide/horizon-ports)), and to Sunrise by arismoko.
