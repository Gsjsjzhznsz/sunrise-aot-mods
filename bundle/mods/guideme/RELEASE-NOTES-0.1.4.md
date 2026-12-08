# GuideME 0.1.4 for Sunrise

## Changed
- The guide item has GuideME's own book texture (as on the mod's icon) instead of the vanilla book.

## Fixed
- Scenes with `zoom` (0.1.2's Java sizing) could be taller than the page's visible area. Big multiblocks then showed
  at the bottom edge or cut off. A scene's box is now at most 80% of the visible page height and the page width, and
  the whole scene is fitted and centred in it.
- Translated guides in languages GuideME itself ships no strings for (zh_cn, ja_jp, ...) stayed in English: the
  language was read from a lang key that in 26.3 is a tag such as `zho-Hans_CN`. GuideME now reads the client's
  selected language, so every `_<lang>/` page folder matches.

## Known gaps
- On this Sunrise version, Java's `/give @p guideme:guide[guideme:guide_id="ae2:guide"]` disconnects the client
  (sunrise#6083); use `custom_data={"guideme:guide_id":"ae2:guide"}`.
- `<PlayerName>` shows "you" (no client player name API); scene particles keep their screen size when zoomed out;
  scenes show living mobs only.
