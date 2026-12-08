# GuideME 0.1.5 for Sunrise

## New
- GuideME's own buttons and messages (Contents, Search, Home, Forward, the guide item, ...) in every language the
  ported mods ship guide pages in: Simplified and Traditional Chinese, Japanese, Korean, French, Brazilian
  Portuguese, Russian, Ukrainian, Turkish and Mexican Spanish, besides English, German and Spanish.

## Changed
- README: the mod icon on top; pictures moved to docs/images.

## Known gaps
- On this Sunrise version, Java's `/give @p guideme:guide[guideme:guide_id="ae2:guide"]` disconnects the client
  (sunrise#6083); use `custom_data={"guideme:guide_id":"ae2:guide"}`.
- `<PlayerName>` shows "you" (no client player name API); scene particles keep their screen size when zoomed out;
  scenes show living mobs only.
