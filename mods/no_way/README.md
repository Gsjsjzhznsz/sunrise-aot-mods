# No Waypoints/Locator Bar (Sunrise port)

A minimalistic [Sunrise](https://playsunrise.net) mod that disables Waypoints/Locator Bar — a 1:1 port of [litetex's `mcm-no-way`](https://github.com/litetex-oss/mcm-no-way) (Apache-2.0).

## Features

When installed on the server side:

- Completely deactivates all waypoint/Locator Bar functionality
  - No waypoints or players are tracked
  - The `locator_bar` gamerule has no effect

Additionally when installed on the client side:

- Provides a keybind to "Always hide the locator bar"
  - Default key: `F10`
  - "Always hidden" is the default
  - The toggle is stored in `no_way.json5` in the config folder, like the original's `no-way.json5`

## How it works on Sunrise

- **Server**: the `[[native.mixin]]` cancels `ServerGame::lan_update_waypoints` at HEAD — the per-tick glue where Sunrise folds the original's `ServerWaypointManager` methods. Nothing is tracked and no waypoint packet is sent.
- **Client**: the `gui_layer_pre` hook cancels the `minecraft:contextual_info_bar` layer while the toggle is on and the server tracks waypoints (the same fact the HUD's locator-bar decision reads); `register` sets up the F10 key mapping and the watched `no_way.json5` config; `client_tick_post` polls the toggle clicks, saves the config and says the change in chat.

## Building

Players install this through Sunrise's launcher, which builds it from source for the exact game build — there are no prebuilt binaries in this repository.

```sh
cargo sunrise-mod check   # compile and API check against the pinned build
cargo sunrise-mod build   # pack a .smod
```

## Credits and licence

- Original mod, idea, features and icon: [litetex](https://github.com/litetex-oss/mcm-no-way) (Apache-2.0).
- Sunrise port: apikun.
- Licensed under the [Apache License 2.0](LICENSE) — the original's licence, kept verbatim in this repository.
- The registry page image is an illustration, not an in-game capture.
