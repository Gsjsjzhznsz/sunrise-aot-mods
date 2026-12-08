# Universal Grid for Horizon

A Horizon port of **Universal Grid 1.21.1-0.3.2** (`starforcraft/Universal-Grid`, MIT,
© Ultramega) for Minecraft 26.3.

The mod is a Refined Storage add-on and contains **two items and no blocks**. This port
carries the family the mod exists for: the **Wireless Universal Grid** binds to a placed
Refined Storage grid and opens that grid's 54-slot network listing **from any distance**,
with Refined Storage's own wireless-grid costs — a 1,000 FE buffer, 5 FE to open and 5 FE
per withdrawal or deposit. The creative variant opens without energy. Both are carried
with their models, textures and five locales.

**Format: the SDK package (Horizon mod API 0.2).** One flat `universalgrid.hmod` holds
`horizon-mod.toml`, `Cargo.toml`, `src/` (the one `impl mod_api::Hooks`, a pure
`runtime.rs` with 10 tests, and the glue) and the content in `assets/` + `data/`.

## What a player gets, and what they do not

- Right-click a placed `refinedstorage:grid` with the item to bind it; right-click in the
  air to open the view. Click a view slot to withdraw the whole stack; click an inventory
  slot to deposit it. The view follows the network while it is open.
- `/universalgrid info` shows the bound grid and the buffer; op `/universalgrid bind` and
  `/universalgrid charge` are the harness controls.

**Not here, on purpose:** the *universal* part — choosing between the wireless grid, the
wireless crafting grid and the wireless autocrafting monitor. Two of those items do not
exist in the parent port and the third is inert, so the selector, its keybinds and its
radial menu are blocked, and the item's recipe is not carried because three of its five
ingredients are those items. `notes.md` has the family table with the exact symbols and the
evidence, and the parent-surface inventory the add-on was checked against first.

## Build and test

```sh
cargo test                                   # the pure rules, 10 tests
cargo clippy --all-targets -- -D warnings
cargo horizon-mod check                      # the SDK gate
cargo horizon-mod build                      # -> target/horizon-mod/universalgrid.hmod
cargo horizon-mod fits universalgrid.hmod --build 0b14f8a
```

The in-game leg is `tools/e2e.sh`, run against a launcher-built game that carries this
package **and the `refinedstorage` port** (the parent whose grid the item opens):

```sh
# a folder holding both ports, built into one game:
ports/_shared/bin/launcher-0.2.92/horizon-launcher native-build <folder-of-ports> --instance e2e --trust-native-code
tools/e2e.sh            # PASS, EXIT:0
SELFTEST=1 tools/e2e.sh # FAIL, EXIT:1 (proves the assertions can fail)
GAME=$CONTROL_GAME tools/e2e.sh  # FAIL, EXIT:1 (the same Nightly, no package)
```

See [`VALIDATION.md`](VALIDATION.md) for the exact evidence.
