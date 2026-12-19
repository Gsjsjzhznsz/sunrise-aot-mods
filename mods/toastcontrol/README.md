# Toast Control for Horizon

Choose which Minecraft toast notifications appear in Horizon. This is a
client-only WebAssembly mod. It uses Horizon's public toast hook and does not
patch or rebuild the game, change advancement or recipe progress, or require a
server-side install.

## Install

1. Close the game and copy `toastcontrol-0.1.0.hmod` into the instance's
   `horizon-mods/` folder, beside the folder's `options.txt`.
2. In the game directory's `horizon-mods.txt`, add or update the line
   `mod.toastcontrol:true`.
3. Start Horizon. Open **Mods > Toast Control > Config** to change the filters.

The mod hides advancement, recipe and tutorial popups by default. System and
music popups remain on. You can change each category independently or block
all toasts or all four standard categories. System notices include resource-pack
and backup messages. The now-playing filter doesn't stop music or hide the
pause menu's song label.

This edition filters new toasts. It does not clear toasts already on screen or
change their position, animation, opacity, or timing.

## Compatibility and build

Built against Horizon 26.3 at
[`1b5101404f39196c540433be43606a7811fc8105`](https://github.com/c4m1r/horizon-minecraft/tree/1b5101404f39196c540433be43606a7811fc8105)
with Horizon's pinned Rust 1.99.1 WebAssembly toolchain. Other builds need
a compatible WebAssembly mod API. A build with no WebAssembly mod support
cannot load this package.

Build with `cargo horizon-mod build --wasm` using the tool from that revision.
If the published SDK is unavailable, use a checkout of the pinned revision,
put this source directory at `local_mods/toastcontrol` inside it, and set the
`horizon-mod-api` dependency path in the mod's `Cargo.toml` to
`../../crates/horizon-mod-api`. The tool will build against the checkout
instead of downloading the SDK. Run `cargo horizon-mod check <file.hmod>`
on the resulting package.

Based on [Toast Control](https://github.com/Shadows-of-Fire/Toast-Control)
by Shadows-of-Fire (Brennan Ward). Licensed under MIT.
