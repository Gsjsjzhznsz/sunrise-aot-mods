# Living scenes: plan (2026-11-28)

The user wants GuideME scenes to show:
- multiblocks formed as they look in game;
- running machines with their block-entity visuals (for example a reactor's whole sphere);
- items placed in blocks;
- animations on repeat:
  - fusion crafting: items flying to the core;
  - Tinkers: a faucet pouring down a smeltery chain while the fill rises.

The consumers are Sunny Evolution and Tinkers. Their exact needs come through the coordinator.

## What Sunrise main (cffe922e60) already gives a scene

`DrawContext::draw_scene(rect, &Scene, SceneView)` draws:

- **Blocks:** up to 4096 blocks, each with a full block state, so formed or active properties show as in the world.
- **Block-entity visuals:** a block can carry a `SceneBlockEntity { id, state, fields }`.
  - `fields` holds nbt, items and data slots.
  - The mod's own Part draws it as in the world, so the reactor sphere and a tank's fluid level come from the mod's renderer, driven by those fields.
  - Parts get the client's `game_time`, so a Part that animates by time animates in a scene too.
- **Entities:** up to 16, living entities only (`GuiEntity`).
- **Particles:** up to 512 live particles.
- **Clock:** a `SceneClock` (id, tick, partial, `animate_blocks`) that runs the blocks' animate ticks and the particles.
- **Frame limit:** at most 4 animating scenes a frame.

What a scene cannot do:

- **Items:** there is no item or item-entity in a scene (`SceneEntity` is living entities only).
- **Fluid blocks:** a water or lava state draws nothing, because the scene draws baked models and block-entity Parts only.
- **Changing blocks:** when a scene's blocks change, its particles start over. Keyframed block changes would reset smoke and sparks at each change.

## GuideME work (no new API needed)

1. **Block-entity fields from structures, complete:**
   - Today `scene_entity` passes only the nbt.
   - Also pass `Items` as `fields.items` (items placed in blocks: pedestals, fusion injectors, casting tables) and data slots where the structure has them.
   - Keep full block-state strings: they already carry formed or active properties, and the base-state fallback is only for unknown properties.
2. **Clock on every scene:**
   - Pass `SceneClock::new(scene index, millis / 50, partial)`.
   - Flames, smoke and drips then run, and the mods' particles show.
   - Pause the clock while the scene is off screen. The cap of 4 animating scenes a frame is fine for a page.
3. **Keyframes:** a new `<Animation period="T">` block inside `<GameScene>`, with children `<At from="a" to="b">` that set block states or block-entity fields for that tick range. The scene repeats every T ticks.
   - Values interpolate where they are numbers: `<Lerp field="tank.amount" from="0" to="4000"/>` for a rising fill.
   - This covers:
     - the smeltery fill;
     - the faucet's `pouring` flag;
     - a fusion core's progress;
     - an active machine turning on and off.
   - Block-state changes restart the scene's particles (see above). Field-only changes don't, because the blocks stay the same.
4. **Items in motion:**
   - `<MovingItem item="..." from="x y z" to="x y z" ticks="a b"/>`.
   - Drawn by projecting the point through the scene matrix (as hover picking already does) and drawing the item there with `DrawContext::item`.
   - Limit: an item drawn this way sits over the scene and blocks can't hide it. That's fine for fusion crafting, where the items fly in front of the injectors.
5. **Entities:** expose `<Entity>` in scenes (living mobs only, up to 16) for the pages that need a mob. The AE2 importer already reads structure entities.

## Missing APIs to file (after a consumer confirms it needs them)

- **Scene items:** items or item entities placed in a scene and depth-sorted with the blocks, so items can be hidden by blocks.
- **Fluid states in scenes:** draw a block's fluid state (water, lava, mod fluids) as the world does, so a pouring stream or an open pool shows.
- **Keep particles across block changes:** let a scene keep its particles when only block states change at the same positions.

## Order

1. Items placed in blocks (fields.items) and the clock: small, and useful at once to AE2, Sunny Evolution and Tinkers.
2. `<Animation>` with field keyframes and lerp (smeltery fill, faucet, reactor states).
3. `<MovingItem>` (fusion crafting).
4. The missing-API requests above, once Sunny Evolution and Tinkers confirm the gaps.

Each step goes onto Dev first and is ported to main-base, with tests in `tests.rs` (parsing and keyframe timing) and an in-game check on my own profile.
