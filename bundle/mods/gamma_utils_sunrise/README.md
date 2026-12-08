# Gamma Utils

An independent Sunrise implementation of the client-side gamma/brightness utility. Raise brightness beyond the vanilla slider, toggle it with a key, and step it while playing.

**Current status:** implemented and verified in-game, including the 7.5x high end, with final gallery screenshots. Registry submission remains before release.

## Features

- Gamma level from **0% to 500%**, with **100% = vanilla**.
- Above vanilla the scale is boosted, so **500% is 7.5x the vanilla brightness** (50% stronger than a linear 5x).
- **G** toggles the effect without changing the chosen level. Turning it back on restores the same level, even after a restart.
- **Holding** a step key repeats the step faster.
- **Enabled** and **Show chat messages** settings. Chat feedback can be turned off completely.
- Client-side only: the mod changes your own rendering and needs no server installation.

## Keys and settings

Defaults (all keybinds are rebindable in Controls):

| Action | Default key |
| --- | --- |
| Increase gamma | `=` |
| Decrease gamma | `-` |
| Toggle gamma | `G` |

Settings (Options > Mods > Gamma Utils > Config):

| Setting | Default | Meaning |
| --- | --- | --- |
| Gamma level | 500% | Level applied while enabled. 100 is vanilla; 500 is 7.5x vanilla. |
| Enabled | Off | Same state G toggles. Stepping also enables it. |
| Show chat messages | On | Print gamma changes to chat. Turn off for a quiet log. |

Stepping changes the level in 10% increments. Holding the key uses the operating system's key repeat, so the level climbs faster. When the effect is disabled, the level is kept, not reset.

## Visual effect

The pinned Sunrise API has no writable gamma or lightmap hook, so this mod carries a small native mixin. At the start of each visual tick it scales the renderer's own gamma by the mod's multiplier. At 100% the multiplier is 1.0 and the player's vanilla brightness slider is untouched; at 0% it is black; at 500% it is 7.5. This affects terrain shading and the lightmap in caves, not just fog.

The two gallery screenshots show the same dark cave at 500% and with the mod disabled. They are the final 7.5x captures.

- [500% gamma](page/gallery/cave-500.png)
- [Disabled / vanilla](page/gallery/cave-off.png)

## Development

```sh
cargo test
cargo sunrise-mod build
```

The package is written to `target/sunrise-mod/gamma_utils_sunrise.smod`. The mod is pinned to Sunrise build `94256510f74e6843754e0a93fd9e4da7e45b1056`; the tool fetches the matching SDK into the ignored `.sunrise/` folder.

The native mixin is declared in `sunrise-mod.toml` and implemented in `src/mixins/brightness.rs`. Player-facing state, settings and key handling live in `src/lib.rs`; the pure percentage arithmetic and its unit tests live in `src/gamma.rs`.

See the [development guide](docs/development.md) for in-game checks and the [architecture notes](docs/architecture.md) for the hook design and verification results.

## Multiplayer

This is a client-only mod. Server owners do not control its settings, but players should still follow the server's rules about client modifications and visual advantages.

## Original project and clean-room rule

The behavior is based on the public description of [Sjouwer/gamma-utils](https://github.com/Sjouwer/gamma-utils), which is licensed LGPL-3.0. Sunrise's clean-room rules treat LGPL projects as off-limits to read or copy, so this repository does **not** contain original Java source, icons, translations, data files or other copied material. Provenance is recorded in [LICENSE](LICENSE) and [docs/architecture.md](docs/architecture.md).

## License

Sunrise-specific code and documentation: [PolyForm Noncommercial License 1.0.0](LICENSE). Original project attribution is recorded there; no original copyrighted material is redistributed here.
