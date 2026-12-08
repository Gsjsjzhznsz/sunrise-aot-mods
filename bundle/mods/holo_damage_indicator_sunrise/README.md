# Holo Damage Indicator (Sunrise)

A Sunrise port of [Holo Damage Indicator](https://github.com/tricube3/holo-damage-indicator): a client-side mod that shows customizable, animated damage and healing indicators above entities.

> **Status:** implemented for the pinned Sunrise build. A client-only install shows the local player's damage and healing; installing the same mod on the server adds the original's damage indicators on nearby creatures and other players. See [architecture notes](docs/architecture.md) for the remaining rendering differences.

The original mod is MIT licensed and is being ported feature by feature while keeping its copyright notice in [LICENSE](LICENSE). The Sunrise-specific port is licensed under PolyForm Noncommercial 1.0.0. The port keeps the original name; this repository and the Sunrise mod id add the `-sunrise`/`_sunrise` suffix because the original Minecraft Java mod is a separate project.

## Features

- Damage and healing indicators rendered above the affected entity, including creatures and other players when the mod is also installed on the server.
- Four animation presets: stationary, rise, arc, and zoom out.
- Configurable damage, critical-damage, and healing text with legacy color codes.
- Damage-source filtering and critical markers with server assist.
- Client-only settings, shown on the mod's Options → Mods page.

Damage is detected from the final health damage of authoritative hits when the server has the mod; a client-only install falls back to the local player's observed health deltas. Sunrise does not expose other entities' health or damage sources to client mods, so the server assist is what restores the original's behavior on creatures. See [architecture notes](docs/architecture.md) for details.

Because Sunrise has no string setting type, the three format templates are edited in `config/holo_damage_indicator_sunrise-client.toml`; the file is generated on first launch and reloaded when changed.

## Multiplayer

The package is client-side and a server installation is optional: the raw damage channel is unnegotiated, so vanilla clients still join and no client is refused for a missing payload. Without server assist, only the local player's damage and healing are shown. Install the same mod version on the server to see damage on creatures and other players, with the original's source filtering and critical markers. Settings remain local; server owners do not control them. Follow the server's rules about client modifications.

## Development

- [Development guide](docs/development.md)
- [Architecture notes](docs/architecture.md)
- [Release checklist](docs/release-checklist.md)
- [Contributing](CONTRIBUTING.md)

Build with `cargo sunrise-mod check` and `cargo sunrise-mod build`. The package is written to `target/sunrise-mod/holo_damage_indicator_sunrise.smod`.

## Credits and license

Original mod by [tricube3](https://github.com/tricube3), under the [MIT License](https://github.com/tricube3/holo-damage-indicator/blob/master/LICENSE). Sunrise port by EAnathos.

Sunrise-specific code and documentation are distributed under the [PolyForm Noncommercial License 1.0.0](LICENSE). Original Holo Damage Indicator code and assets remain under the [MIT License](https://github.com/tricube3/holo-damage-indicator/blob/master/LICENSE), with the original notice preserved in [LICENSE](LICENSE).
