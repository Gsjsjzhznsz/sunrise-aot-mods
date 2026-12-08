# Fast Totem: project notes for Claude

## What this is
Fast Totem is a native Rust mod for Sunrise (Minecraft client). Shift+clicking a
Totem of Undying in the inventory sends it to the offhand instead of the normal
quick-move.

How it works:
- `screen_mouse_button_pressed_pre` intercepts shift+click and cancels the quick-move.
- `client_tick_pre` sends the `Swap` click to the offhand. The mouse hook's host is
  read-only, so the click is sent on the next tick.
- Item lookup uses `host.item_key(&Identifier)`.

## Build and check
- Build is pinned to Sunrise build `9425651`. Do not change the pinned build without a reason.
- `cargo sunrise-mod check`
- `cargo test`
- Run in game:
  `cargo sunrise-mod run --resources ~/.local/share/sunrise/game -- --world Test --creative`

## Registry and release
- Registered in sunrise-org/sunrise-mods as PR #706 (repo `brysmax/sunrise-fast-totem`).
  Waiting for merge. Do not close it and do not open another registration.
- After the registration is merged, publish with `cargo sunrise-mod release <version>`
  from the package folder. Do not hand-upload a release, because it is not signed.
- Do not change the mod ID or kind while the registration is open.

## Page and assets
- `sunrise-mod.toml`: manifest.
- `page.toml`: summary, description (Markdown, at least 125 characters), categories, screenshots.
- `page/`: screenshots referenced by `page.toml`, PNG or JPEG, each at most 5 MiB.
- `icon.png`: project icon, square, 512x512. Do not use Mojang assets (for example the
  Totem of Undying texture) in anything published.

## Open items
- Icon: `icon.png` still needs a final version.
- Screenshot: `page/fast-totem.png` must be a real in-game capture.
- Confirm the `utility` category is valid in `registry/categories.toml`.
- Test the mod in the inventory and in open containers (the container_menu path is not yet verified).
