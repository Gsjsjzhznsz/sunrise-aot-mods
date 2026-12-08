# GuideME 0.1.3 for Sunrise

## New
- **The guide item**, as in Java GuideME: `guideme:guide`, a book that opens one guide. The GuideME creative tab has
  one per installed guide, named after it ("GuideME Guide", "Applied Energistics 2 Guide", ...). Right-click it to
  open that guide.
- By command: `/give @p guideme:guide[custom_data={"guideme:guide_id":"ae2:guide"}]`.

## Changed
- GuideME is now a **both-sides** mod (it adds an item): install it on servers too, as in Java.

## Known gaps
- On this Sunrise version, Java's own `/give @p guideme:guide[guideme:guide_id="ae2:guide"]` disconnects the client
  when the "Gave 1 [Guide]" chat line arrives (sunrise#6083, fixed in later Sunrise). Use the `custom_data` form above;
  the creative tab's guides already do.
- The item uses the vanilla book look.
- From 0.1.2: `<PlayerName>` shows "you" (no client player name API); scene particles keep their screen size when
  zoomed out; scenes show living mobs only.
