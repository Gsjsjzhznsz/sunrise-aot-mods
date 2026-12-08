# SDK notes — Sunrise `ba1f24e4ad41246b558230aa665539dc768b1287`

Pinned published SDK only. `cargo sunrise-mod check` reports: **Made for ba1f24e**.

## Project shape

- Root `Cargo.toml` is the mod package (`mod-ironchest`, lib `mod_ironchest`); `core/` is a
  path dependency. A `[workspace]` table in the mod manifest is refused by the published tool
  ("[workspace] is refused"), so the core crate runs with
  `cargo test --manifest-path core/Cargo.toml`.
- `sunrise-mod.toml`: `side = "both"`, `[native] game = "26.3"`, sunrise pin above.
- `src/lib.rs` has exactly one `#[mod_api::sunrise_mod] impl Hooks for Mod`.

## Hooks used (exact generated signatures)

```rust
fn blocks(&self, ctx: &RegistrationContext, event: &mut BlocksEvent<'_>);
fn items(&self, ctx: &RegistrationContext, event: &mut ItemsEvent<'_>);
fn register(&self, r: &mut dyn Registrar, ctx: &RegistrationContext);
fn data_pack_files(&self, host: &mut dyn ServerHost, event: &mut DataPackFilesEvent<'_>);
fn build_creative_mode_tab_contents(&self, host: HostSide, event: &mut BuildCreativeModeTabContentsEvent<'_>);
fn use_item_on_block(&self, host: HostSide, event: &mut UseItemOnBlockEvent<'_>) -> Flow;
fn mod_container_viewers(&self, host: &mut dyn ServerHost, event: &mut ModContainerViewersEvent<'_>);
```

Part hooks (on `BlockEntityPart: BlockPart`):

```rust
fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>);
fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>);          // no Host parameter
fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound>;
fn block_entity_client_tick(&self, event: &mut BlockEntityClientTickEvent<'_>);
fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool>;
fn on_chunk_unloaded(&self, host: HostSide<'_>, event: &mut OnChunkUnloadedEvent<'_>);
fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>);
```

`#[mod_api::sunrise_part]` marks each Part impl. `BlockEntityPart` is attached with
`r.block_entity_part(&kind, Part)`, menus with `r.menu_part(menu, Part)`.

## Registration

```rust
let kind = r.block_entity_type("chest").blocks(&ids).build();
r.block_container(&block, ModContainer {
    slots, faces: [Vec<usize>; 6], inputs: Vec<usize>, outputs: Vec<usize>,
    insert_rules: Vec<ModContainerInsertRule>, menu: Option<String>,
});
r.register_menu_screen(menu_id, Arc::new(|host, open| Some(MenuScreen::new(layout))));
r.block_key(id), r.item_key(id)
```

- Block/custom menu types are content data: `data/ironchest/sunrise/menu/<path>.json`
  (`{"slots":N,"player_inventory":true}`).
- `block_container` with a matching custom menu opens when the block is used; the automatic
  `ITEMS` handler enforces `insert_rules` and `faces`.

## Handles and ids

```rust
stack.item().id(host) -> Option<&str>        // item id, not host.item_key_id
block.id(host) -> Option<&str>              // block id, not host.block_key_id
level.block(host, pos), level.block_state(host, pos)
level.block_property(host, pos, "facing")
level.set_block(host, pos, state, BlockUpdateFlags::NEIGHBORS | CLIENTS | SKIP_BLOCK_ENTITY_SIDE_EFFECTS)
BlockState::of(&host.block_states(), key, &[StateConstraint::new("facing", facing)])
handle.viewers(host), handle.name(host), handle.data(host)
handle.merge_data_quiet(host, compound), handle.set_changed(host), handle.sync(host)
handle.set_name(host, name.as_deref())
```

`Compound::get` takes `&JavaString`; use `JavaString::from("key")`. `Tag` keys are
`Int`, `Long`, `String`, `List`, `Compound`.

## Textures/drawing

```rust
draw.cube(from, to, [Option<CubeFace>; 6], tint)   // 16 texels per block
CubeFace::new("ironchest:block/iron_chest_side")
draw.item(&stack, ItemDisplayContext::Fixed, Some(owner_yaw), seed)
draw.push/pop/translate/rotate_about/scale
draw.animation_time() -> f64
```

`block_entity_submit` receives `entity: BlockEntityDataView`; client item slots are empty, so
synced display stacks must be read from `entity.nbt()`.

## Upgrade transaction

```rust
let place = ItemPlace::BlockEntity { level, pos, side: None, slot };
place.with_stack(host, |view| view.project()) -> Option<ItemStack>
host.transaction(|host, tx| { place.insert(host, tx, &ItemResource::of(&stack), count) })
```

`ItemPlace::Strict(Box::new(place))` keeps a stack in its named slot. `SKIP_BLOCK_ENTITY_SIDE_EFFECTS`
prevents the old container from spilling while its contents are migrated.

## Caveats found

- A `[workspace]` in the mod manifest is refused by the tool; core is a path dependency.
- `Hooks::data_pack_files` now also gets a `ServerHost` and a `DataPackFilesEvent`.
- `HostSide` must be matched; there is no implicit host on the global item-use hook.
- The published API exposes `ITEMS` only (no separate `STORAGE` key); `ModContainer` inserts and
  `BlockEntityPart::can_place_item` are the two storage-side enforcement points.
- Entity goals are add-only, so the vanilla ocelot "sit on chest" predicate is out of scope.
