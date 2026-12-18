# Changelog

## 0.6.0

- **Latest Sunrise:** works on Sunrise Dev 2026-12-02 · 814d486.
- **Floating menu:** a second menu style, under **Settings > Style** (Classic or Floating). Six panels you can drag
  anywhere, each header showing the sky of your world: At a glance, Survival, Action, In the world, View and Daybreak.
  Click a module to turn it on or off — the light spreads from your cursor, sparks fly, the panel nudges, and each row
  plays its own soft chime. Right-click a module, or click its arrow, for its options inside the panel. Click a header
  to fold it; drag it to move it, with guides for lining panels up.
- **Search that finds more:** both styles now also cover setting names and forgive small typos ("armroe",
  "cordinates"), and the floating style also matches a panel's name. Enter toggles the best match; Esc clears.
- **Menu sounds:** Soft (default) or Full under **Settings > Sound**. The floating menu plays its own quiet synthesised
  notes at once instead of waiting for the game's next tick.
- **Layout is remembered:** panel positions, folds and open options are kept, and **Reset layout** is in Settings.
- Classic stays the default, so your screen is unchanged until you switch.

## 0.5.0

- **Fullbright:** now works on servers too, not only in your own worlds (client-side only).
- **Keystrokes:** your movement keys and mouse clicks on screen, with optional clicks per second.
- **Attack indicator:** a bar under your crosshair that fills as your swing comes back to full strength, and can hide when full.
- **Pace:** how fast you are going in blocks per second or km/h.
- **Light level:** block and sky light where you stand, and whether monsters can spawn there.
- **Item use:** a bar under your crosshair while you eat, drink, draw a bow or use an item, with seconds left.
- **Chat clock:** your world's time next to each chat message, with a 24-hour option.
- **Chunk borders:** lines on the ground at every chunk edge around you (1-6 chunks).
- **Clear fog:** see further through water, lava, powder snow and darkness (Light or Off).
- **Steady FOV:** keep your field of view still when you sprint, fly or get a speed boost.
- **Clean view:** hide your hand and the block outline you look at (separate toggles).
- Features added after 0.2 start switched off if you already use Daybreak, so your screen stays as you made it.

## 0.4.0

- **Waypoints by coordinates:** in Waypoints, type a spot's X, Y and Z, or press **Paste** to fill them from the
  clipboard (`-19444 -42 -10739`, `X: ... Y: ... Z: ...` and `/tp ...` lines all work). Ctrl+V pastes too, in the
  coordinate fields and while renaming a waypoint. Enter adds the spot. The spot goes in the world you are in.

## 0.3.0

- **Fullbright:** press **N** to see in the dark, as if every corner had a torch. It fades in and out, and has a
  strength. Only in your own worlds: on somebody else's server it leaves the screen alone, as Sunrise itself does.
- **Safe light:** press **H** to mark the ground where monsters can appear. Red is dark enough at any time, blue only
  at night. A torch makes the marks around it shrink away.
- **Compass:** a strip at the top of your screen that turns with you, with your waypoints and last death on it.
- **Supplies:** how many you have left of what you hold, your arrows, rockets, torches and totems, and free slots.
- **Pickups:** what you just picked up, added together, so you notice what a chest or a creeper cost you.
- **Low fire:** flames cover less of your view while you burn, or none at all.
- Features added after 0.2 start switched off if you already use Daybreak, so your screen stays as you made it.

## 0.2.0

- **Waypoints:** press B to mark where you stand. Look at a mark to see its name and distance. In the menu, click a name to
  change it, or its diamond for another color. Every world and server has its own.
- **Last death:** a skull marks where you died until you get back there.
- **Zoom:** hold C, and scroll to change how close. It also works with the screen hidden (F1).
- **Hidden hunger:** a thin bar above your food shows saturation. Hold food to see what it would add.
- All keys can be changed in the menu or in Controls, and can be mouse buttons.
- Undo also brings back removed waypoints.

## 0.1.0

The first release, for Sunrise Nightly 2026-11-20.

- On screen: coordinates, clock, speed, armor and tools, and effects.
- One menu on Right Shift, with search, undo, presets and a first-run card.
- Drag anything on screen to move it, scroll over it to resize it.