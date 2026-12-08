# Changelog

## 0.5.8 (2026-11-29)

- Recipe bookmarks, as Java JEI's: the bookmark key (A) over a recipe's arrow or "+" bookmarks that recipe. It shows
  in the bookmark bar as its output with a gold corner and opens that one recipe; Shift-click takes it away.
- Joining a world builds JEI's index once, when both the server's recipes and its sources (world generation, drops,
  trades) are in, not once for each: one short pause at join instead of two. Opening a screen before they arrive
  still shows the list at once.

## 0.5.7 (2026-11-29)

- Pinned to Sunrise Dev 2026-11-26 (ba1f24e). Bookmarks are a file in the game's `config/` folder (`Host::config_dir`). `/jei` commands run through client command executors. Give: in creative as before; out of creative, cheat mode asks the server with `/give`, which checks the player may.
- The server sends its recipe types again (off since 0.5.3 for sunrise-org/sunrise#4060, fixed in this build): native mods' recipes that live only in their own data show in JEI.
- Much faster: JEI made its item index again, or counted every recipe, on every frame, even with no screen open (ten mods: 16 FPS). It now builds once when the server's recipes arrive and again only when something changes (recipes re-sent, `/reload`, a creative catalog built, tags reloaded). An idle frame costs JEI about 4 microseconds. The item list works out each page once and only draws it after that.
- Clicking an item in the list shows its recipes when the button is released over it, as in Java JEI; the screen under the list never sees the press, a hold or a drag.
- The screen's own tooltips draw over JEI's item list, not under it.
- Recipe window: the screen under it is dimmed, and a click on a creative tab behind it no longer opens that tab.
- Animated cards: the furnace's arrow fills and its flame burns down; `RecipeDef::animated_dir` animates a sprite part from any side, as JEI's `IDrawableAnimated` (an energy bar can drain). Category JSON takes `"animations"`.
- Search: `%building` matches the items of creative tabs whose name contains it, as Java JEI's `%`; `#ingot` matches every tag whose name contains it (`#c:ingots`); `@ae2` and `@hnn` match a mod's id, its full name or its initials. Ctrl+V pastes, Ctrl+A selects the text, Ctrl+C and Ctrl+X copy and cut it, and Ctrl+C over an item copies its name.
- Tooltips name the mod once (the full name).
- Bookmarks start at the screen's left edge and fill left to right, with no slot frames, clear of a screen's side panels.
- Shapeless recipes say "Shapeless" beside the icon.
- Ghost ingredients, as Java JEI's `IGhostIngredientHandler`: `jei::ghost::register(menu, targets, accept)` lists the places on a mod's screen that take an item dragged from JEI's list (a filter slot); JEI outlines them during the drag and hands the dropped stack to the mod.
- For other mods: `RecipeDef::cycle_text` (lines that step through values, translated), `RecipeDef::text_wrapped` and JSON `"wrap"`/`"center"` (text wrapped to the card, cards grow to fit), `api::show_recipes`/`show_uses`. With GuideME installed, R and U over an item in a guide open its recipes in JEI and close the guide.
- New categories, as Java JEI's: Brewing (every brewing recipe the game has, other mods' too), Composting (every compostable item and its chance) and Anvil (repairing with a material, combining two damaged items, and enchanted books on every item they apply to).
- Fluids are listed after the items, as in Java JEI: hover for the name, click for the recipes that make or (right click) use them.
- JEI's own text in eleven languages (English, Spanish, German, French, Portuguese, Russian, Chinese, Japanese, Korean, Italian, Polish), and the source tabs' titles, Shapeless and fuel lines translated.
- An options button beside the search box opens JEI's options: cheat mode (a click gives the item: left a stack, right one), edit mode, the bookmark bar and the item list on or off; Ctrl+O shows or hides the item list, as in Java JEI. Kept in `config/jei/options.txt`.
- Hiding items, as Java JEI's edit mode: `/jei edit` turns it on and off; in it hidden items show on red, Ctrl-click hides an item or shows it again, Ctrl-Shift-click every stack of it. Kept in `config/jei/hidden.txt`.
- `/jei areas` outlines and names every area the item list keeps clear of; `/jei perf` shows JEI's own time per frame.

## 0.5.6 (2026-11-24)

- Pinned to Sunrise Dev 2026-11-24 (f8aa80e).
- A registry page (`page.toml`, screenshots), licence notices and listing metadata; a release workflow for the repository.

## 0.5.3 (2026-11-21)

- Fixes rejoining a saved world on the Sunrise Nightly of 2026-11-20: with 0.5.2 the game dropped the connection a few
  seconds after spawning. JEI no longer asks the server for its recipe types, which this Nightly can't do yet
  (sunrise-org/sunrise#4060). Until that is fixed, some recipes that native mods define only in their own data may not
  show; vanilla's, content mods' and Iron Furnaces' recipes do.

## 0.5.2 (2026-11-20)

- Updated for Sunrise Nightly 2026-11-20 (`9425651`), using its world-scoped creative catalog for the item list.

## 0.5.1 (2026-11-19)

- Every mod's recipes now show: JEI asks the server for every recipe type, so AE2's, Tinkers', Ender IO's and other
  native mods' crafting, inscriber, charger and machine recipes reach the client (9193 cards with the test pack, up
  from 5768).
- Scroll over a slot that holds several items (a tag such as any rubber, or several outputs) to step through them;
  slots holding the same list in a recipe step together, and cycling resumes when the pointer leaves the recipe.
- `/jei show` waits for the recipe index instead of dropping the request, and says so in chat when nothing makes the
  item; the open window survives an index rebuild. New `/jei why <item>` names what makes and uses an item.
- A launcher icon (`icon.png`).
- Pinned to the Nightly of 2026-11-19 (`ed3ac19`).

## 0.5.0 (2026-11-17)

- New tabs for where things come from, read from the server's data: World Gen (ore height graphs), Block Drops,
  Mob Drops (the mob drawn, its spawns, XP and drops), Chest Loot, Archaeology, Fishing, Piglin Bartering, Shearing,
  Villager Trades, Other Sources and How To Get It.
- Villager trades go to the professions that offer them (26.3's tags), with the profession's clothes, work station
  and level name; structure-only mobs name their structure (shulkers: End Cities).
- The item list is the creative inventory's: no operator or technical items, no uncraftable potions or tipped arrows.
- Recipes with nothing to show, and blocks that simply drop themselves, have no card.
- Smithing trims show the trimmed armour; loot counts are per stack (not times the rolls); concrete shows its powder
  and water.
- The recipe arrow is drawn clean (no dark box); long card lines end in "…"; inventory tooltips no longer draw under
  the recipe window.
- Known, in Sunrise: on the pinned Nightly some mobs drawn in the window lose faces (chicken legs) or show their body
  through their clothes (villagers). Fixed in Sunrise by sunrise-org/sunrise#2365; JEI needs no change for it.

## 0.4.0 (2026-11-17)

- First release for Sunrise: pinned to the Nightly of 2026-11-16 (game commit `234db8df62`), built from Sunrise's
  mod API instead of the arismoko/horizon fork's.
- The "+" check asks the server by recipe id (`transfer_recipe_check`), as Sunrise's API now takes it.
- The item panel pages with the mouse wheel through Sunrise itself; the fork's internals injection is gone.

## 0.3.1 and earlier

Releases for the arismoko/horizon fork (`horizon-jei`).
