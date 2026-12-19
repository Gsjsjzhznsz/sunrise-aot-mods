![Durability Ping banner](banner.png)

<p align="center">
  <a href="https://github.com/SkyeSlav/durability-ping/releases/latest"><img src="https://img.shields.io/github/v/release/SkyeSlav/durability-ping" alt="Latest release"></a>
  <a href="https://github.com/SkyeSlav/durability-ping/actions/workflows/sunrise-release.yml"><img src="https://img.shields.io/github/actions/workflow/status/SkyeSlav/durability-ping/sunrise-release.yml" alt="Release build status"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/SkyeSlav/durability-ping" alt="License: MIT"></a>
  <a href="https://github.com/SkyeSlav/durability-ping/commits/main"><img src="https://img.shields.io/github/last-commit/SkyeSlav/durability-ping" alt="Last commit"></a>
</p>

<p align="center">
  <a href="https://github.com/SkyeSlav/durability-ping/stargazers"><img src="https://img.shields.io/github/stars/SkyeSlav/durability-ping" alt="Stars"></a>
  <a href="https://github.com/SkyeSlav/durability-ping/releases/latest"><img src="https://img.shields.io/github/downloads/SkyeSlav/durability-ping/total" alt="Downloads"></a>
  <a href="https://github.com/SkyeSlav/durability-ping"><img src="https://img.shields.io/github/languages/top/SkyeSlav/durability-ping" alt="Top language"></a>
  <a href="https://github.com/starling-client/starling"><img src="https://img.shields.io/badge/Starling-0.9.2-1f1e48" alt="Built for Starling 0.9.2"></a>
</p>

Warns with a red action-bar message and a double ping sound when a held tool, weapon, or armor piece is about to break. A clean-room port of Durability Ping by karlsson1000 (MIT) for Sunrise and Starling.

- **Names every low item** at 10% durability left by default, with Unbreaking taken into account (Unbreaking III warns at 20%). The notice lists the main hand, off hand, and any low armor pieces by name, stays up while they are held or worn, and clears the moment nothing low is in use.
- **Watches all six slots**: main hand, off hand, helmet, chestplate, leggings, boots. Elytra works through the chest slot.
- **Double ping, then reminders**: two quick pings when an item crosses the threshold, so the sound does not blend with vanilla XP pickups, then a reminder double ping while the notice stays up, every 30, 20, or 10 seconds depending on how many uses the most urgent item has left.
- **Re-warns after repair or replacement**: fixing an item, or swapping in another low-durability one of the same type, warns again.

## Install

1. Download `durability-ping-1.0.0.smod` from the latest release.
2. On Starling, import the `.smod` from the Content Library. On the Sunrise launcher, put it in the `sunrise-mods` folder of your game directory.
3. Start the game. The mod is on by default.

Build it from this repo if you want (needs Rust 1.99+ and the `cargo-sunrise-mod` tool; the tool fetches the pinned SDK itself):

```sh
cargo sunrise-mod build   # target/sunrise-mod/durability-ping-1.0.0.smod
```

## Settings

Options > Mods > Durability Ping:

- **Warn at (% durability left)**: 1 to 50, default 10.
- **Warning sound**: on by default.

## Limitations

- The action-bar line shares its one slot with the server's own action-bar messages and jukebox lines. While the warning is up, the mod blocks server action-bar lines where it can and re-asserts its own line at once when one gets through, so the two do not take turns blinking; a server line sent as a packet may still flash for a tick, since that packet cannot be cancelled. If a server keeps overwriting the warning anyway, the mod also shows it as one tagged chat line that updates in place and is removed when nothing is low any more.
- A direct hotbar swap to a more damaged item of the same type, with no empty tick in between, looks like the old item wearing down, so it does not warn. Swapping after the old item breaks (the usual case) warns normally.

## Credit

Inspired by Durability Ping by karlsson1000 (MIT). This is a clean-room rewrite for Sunrise and Starling, no code from the original is used.

## License

MIT, see [LICENSE](LICENSE).
