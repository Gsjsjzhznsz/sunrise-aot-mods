# IronChest Sunrise port — state

Pinned SDK: `ba1f24e4ad41246b558230aa665539dc768b1287` (dev-2026-11-26-ba1f24e)
License: GPL-3.0-or-later (LICENSE = upstream GPL-3.0 text)

## Gate status

- [DONE] Gate 0 — SDK discovery, skeleton, empty mod builds against published SDK.
- [DONE] Gate 1 — pure core: 29 tests (tiers, upgrades, inventory, crystal, layout).
- [DONE] Gate 2 — native vertical slice: 8 blocks registered data-driven, single BE Part,
  single menu factory, in-place upgrades, rendering; clippy clean, `.smod` built.
- [DONE] Gate 3 — all 8 tiers + 9 upgrades + vanilla chest upgrades, DirtChest dual filter,
  crystal top-8 dirty sync, generated assets/data, 4 asset/integration tests.
- [DONE] Gate 4 — edge audit, final fmt/clippy/tests, packaged `.smod`.

## Verified counts

- `cargo test --manifest-path core/Cargo.toml`: **29 passed, 0 failed**.
- `cargo test` (mod + integration): **4 passed, 0 failed** (3 asset tests + 1 datagen test).
- `cargo clippy --all-targets -- -D warnings`: clean (root and core).
- `cargo fmt --check`: clean (root and core).
- `.smod`: `target/sunrise-mod/ironchest.smod`, **103 KiB / 143 entries**,
  sha256 `c600b9c71e8c0a2c0ce4e703a0c11a5ca099cc115005386036bcbb939fcf6f38`.
- `cargo sunrise-mod check`: **Made for ba1f24e** (published SDK pin).

## Design notes / SDK caveats

- One block entity type `ironchest:chest` for all tiers. Tier comes from the block key; items are
  engine-managed container slots (`ModContainer`), so there are no duplicate 108-slot structs.
- `open_count` is persisted in NBT and updated from `mod_container_viewers` (open/close edges),
  not polled every tick. Crystal `top_items` is dirty-checked and debounced to 5 ticks.
- Client lid easing is a client-only position map; `prev_lid_angle` is implicit in the easing.
- Vanilla double chests are refused by reading the `type` property; upgrades skip the old
  container's spill while migrating snapshotted stacks.
- Comparator output is provided by the engine's container path (core formula tested).
- `[workspace]` is refused in the published mod tool, so `core/` is a path dependency and is
  tested with its own `--manifest-path`.
- Ocelot sit-on-chest predicate is not replaceable (entity goals are add-only) — intentionally
  skipped.
