# Daybreak

A survival client mod for [Sunrise](https://playsunrise.net), the Rust rewrite of Minecraft: Java Edition 26.3.
It puts what you need on screen and keeps the rest out of the way.

![The Daybreak menu over a world at dawn](page/menu.jpg)

**Press Right Shift** to open the menu. Type to search, drag anything on your screen to move it, scroll over it to
resize it, and press Ctrl+Z to undo.

| | |
| --- | --- |
| Coordinates | Position, biome, direction, and the matching Nether position |
| Clock | Your world's time and day |
| Speed | Frames per second, and ping on servers |
| Armor and tools | Uses left in what you wear and hold, with a warning when low |
| Effects | Potion effects and their time left |

Daybreak only runs on your computer. It sends nothing to servers and automates nothing.

## Install

1. Download `daybreak-0.1.0.smod` from the [releases](https://gitlab.com/StripedSilver/daybreak/-/releases).
2. In the Sunrise launcher, open **Mods > Installed > Add from source** and choose the file.
3. Turn Daybreak on and play.

Daybreak 0.1 is made for Sunrise Nightly 2026-11-20. The launcher says whether it fits another build.

## Develop

`scripts/dev.sh` builds with the Sunrise launcher's own Rust (`sunrise-launcher rust install`) and the
[newest mod tool from main](https://playsunrise.net/docs/modding/start/install-tool); the Nightly's older tool refuses
`page.toml`.

```sh
scripts/dev.sh build              # target/sunrise-mod/daybreak.smod
scripts/dev.sh test               # menu logic, without the game
scripts/dev.sh run --world Test   # a separate game folder under target/
```

| File | What it holds |
| --- | --- |
| `src/features.rs` | Every feature, option and preset, as one table |
| `src/app.rs`, `src/app/view.rs` | The menu: what it does, and how it draws |
| `src/paint.rs`, `src/motion.rs`, `src/sky.rs` | Drawing, mouse, springs, the header's sky |
| `src/doc.rs` | Saved settings and undo |
| `src/game.rs`, `src/lib.rs` | The only files that touch Sunrise's API |

`design/` is the interactive mockup the menu was designed in.

The code lives on [GitLab](https://gitlab.com/StripedSilver/daybreak); GitHub holds a mirror, because Sunrise installs mods
from there. Please report problems on GitLab. Licensed under [MIT](LICENSE).

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.