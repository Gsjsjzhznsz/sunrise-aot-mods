# GuideME 0.1.2 for Sunrise

## New
- **Living scenes:** scenes run on their own clock, so fire burns, smoke rises and machines animate. Blocks can hold items.
  - Scenes can show living mobs (`<Entity>`) and block outlines (`<BlockAnnotation>`).
  - `<Animation>` with `<At>`, `<Lerp>` and `<MovingItem>` plays on repeat. This is a GuideME extension.
- **New page tags:** `<KeyBind>` shows the player's key, `<PlayerName>`, `<CommandLink>` runs a command as if typed in chat, and `<FloatingImage>`.
- **Navigation:** a Forward button next to Back. Back and Forward also step through the gallery and searches.
- `<GameScene zoom>` sizes the scene's box as in Java, so big multiblocks get room.
- GuideME has its own guide: "Using the guide" and "Living scenes".

## Fixed
- Closing the guide with its x or a CommandLink left an empty screen open, so `/guideme` could not reopen it.

## Known gaps
- `<PlayerName>` shows "you": Sunrise has no API for the player's name on the client.
- Particles in a scene keep their size on screen when you zoom the scene out (Sunrise renders them that way).
- Scenes can show living mobs only: Sunrise's scene API takes no other entities (items, minecarts).
- No guide book item yet: use W over an item, or `/guideme`.

## Performance
- 0 ms per server tick (GuideME has no server hooks). Nothing measurable per frame while the guide is closed.
