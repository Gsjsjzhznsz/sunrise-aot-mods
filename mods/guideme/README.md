# GuideME for Sunrise (the W guide)

<img src="docs/images/icon.png" alt="GuideME icon" width="128">

AE2's guidebook (LGPL-3.0; see `LICENSE`, `NOTICE`) as **one shared library mod** for [Sunrise](https://playsunrise.net)
(Minecraft Java 26.3), mod id `guideme`, version 0.1.5, on both client and server (it adds the guide item). Applied Energistics 2, Iron Furnaces,
Hostile Neural Networks, Tinkers' Construct, JEI and Jade for Sunrise read their guides through it.

![A living scene: a cow, a burning campfire and a furnace, turning in the guide](docs/images/living-scene.png)
![The guide's own pages: navigation, Home, Search, Back and Forward](docs/images/using-the-guide.png)
![KeyBind, PlayerName and CommandLink in a page](docs/images/keybind-commandlink.png)

## The guide item

As in Java GuideME, `guideme:guide` is a book that opens one guide. GuideME's creative tab has one per installed
guide, named after it. To make one by command: `/give @p guideme:guide[custom_data={"guideme:guide_id":"ae2:guide"}]`.
On bases with sunrise#6083, Java's `guideme:guide[guideme:guide_id="ae2:guide"]` works too. GuideME 0.1.3 is a
both-sides mod: install it on the server too.

## Adding a guide to a mod: files only

1. Put the pages in **`assets/<your namespace>/ae2guide/`** (assets, not data: the client reads them with a client
   reload listener; Sunrise gives a client no data files). Upstream ports have them in `data/<ns>/ae2guide/`:
   move or copy the folder, unchanged.
2. Optional: in `sunrise-mod.toml`, `[dependencies] guideme = { version = "^0.1", optional = true }`, so the
   launcher orders it and players see the link. Nothing in `Cargo.toml`, no code.
3. Optional: `ae2guide/guide.json`: `{"title": "<ns>.guide.title", "start": "index.md", "recipe_types":
   ["<ns>:<type>"]}` (title is a translation key or text; `recipe_types` are more types `<RecipeFor>` looks in).
   Without it the title is the key `<ns>.guide.title`, the start page `index.md`.

What is read (the same as AE2's guide and our upstream tools write):
- **Pages**: `*.md` with YAML front matter: `navigation: {title, parent, position, icon}`, `item_ids: [..]`
  (W over those items opens the page), `categories: [..]`.
- **`index.json`** (our tools' index: `items`, `titles`, `titles_<lang>`, `parents`, `positions`, `icons`,
  `requires`) fills what the front matter leaves out.
- **Other mods**: a page's `requires: [..]` (front matter or index; an item of each other mod it is about) keeps it
  out of the navigation unless they are all in the game, and `<IfMods items="a:x,b:y">...</IfMods>` shows its part
  only then (the tags never show).
- **Translations**: `_<lang>/<same path>.md` (AE2's layout, e.g. `_es_es/index.md`), chosen by the game's language
  (the API has no read of it: GuideME's own lang files carry `guideme.lang_code`, so en_us, es_es and de_de are
  recognised; other languages need a lang file with that key); English where a page has none. UI strings in `assets/guideme/lang` (en, es, de).
- **Scenes**: `<GameScene>` with `<ImportStructure src="x.snbt"/>` (structure SNBT, read here), our tools'
  `x.json` (`{"blocks": [[x,y,z,"id[props]"] | [x,y,z,"id",{props}]]}`; a `.snbt` src falls back to the `.json` of
  the same name), inline `<Block id x y z/>`, `<IsometricCamera yaw pitch/>`, and the annotations
  `<BoxAnnotation min max>`, `<LineAnnotation from to>`, `<DiamondAnnotation pos>`, `<BlockAnnotation pos>`
  (`color`, `thickness`; the text inside is the tooltip over the mark), and `<Entity id x y z rotationY data/>`
  (living mobs, at most 16).
- **Living scenes**: every scene runs its own clock (flames, smoke, the mods' particles), and block entities are
  drawn by their mod's renderer from the `nbt` given (`<Block ... entity="ns:type" nbt='{...}'/>`, or the
  structure's own), with a structure's `Items` as the items placed in the block. A scene can also change over a
  repeating period: `<Animation period="T">` with `<At x y z ticks="a b" id="state" entity nbt/>` (a block for
  those ticks; `minecraft:air` removes it), `<Lerp x y z ticks="a b" field="tank.amount" from to/>` (a number in
  the block entity's fields, a dotted path, rising or falling) and `<MovingItem item from to ticks/>` (an item
  flying in a line, drawn over the scene). Ticks are 20 a second.

Markdown and tags: headings, paragraphs, **bold**, *italic*, `code`, links to pages (relative, `../x.md`),
`<ItemLink id/>`, lists (nested, numbered), quotes, code blocks, tables, rules, `<ItemImage>`, `<BlockImage>`,
`<ItemIcon>`, `<Row>`/`<Column>`/`<ItemGrid>`, `<RecipeFor id/>`, `<Recipe id/>`, `<SubPages/>`,
`<CategoryIndex category/>`, pictures (`![alt](src)`, `<img src alt/>`, `<FloatingImage src/>`), `<KeyBind id/>`
(the key a mapping is bound to), `<PlayerName/>`, `<CommandLink command>text</CommandLink>` (runs the command).
Ids without a namespace are the guide's own.
- **Pictures**: `src` is read as GuideME reads it (relative to the page, `/x.png` from the guide's root, `ns:x.png`
  from that namespace's guide root), the PNG where the page has it in `ae2guide/`, drawn straight from there. A copy
  under `assets/<ns>/textures/gui/ae2guide/<path>` or `textures/gui/guide/<path>` (from the GUI atlas, where our
  upstream tools and older guides put them) is still read when `ae2guide/` has none. It is drawn at its own size,
  shrunk to the page's width; a missing one shows its alt text as `[alt]`.

## Using it

- **W** over an item in any container screen (a key mapping, `key.guideme.open`, rebindable in Controls) opens its
  page; W or Esc closes it, Backspace goes back. JEI for Sunrise opens it for W over its panel and its window.
- `/guideme <namespace> [page]` opens a guide's start page on the guide's own screen, over the world.
- **Home** (the main menu): `/guideme` alone, W over an empty part of an inventory window, or the Home button on
  any guide page. A search field at the top (focused: just type) filters the gallery live by mod name or id, every
  word matching, any case; the gallery shows one tile per installed mod with a guide (the mod's icon from its
  manifest's `icon` under `assets/`, else its guide's start-page item, else its initial on a colour of its own) and
  its name. Click a tile or pick one with the arrows and press Enter; Backspace edits the search, Esc closes. The
  tiles reflow to the window and GUI scale, scroll with the wheel (a bar shows when they overflow), and the
  search and scroll are kept for the next open.
- Navigation tree on the left (icons, indented by parent, scrolls), Search, Home, Back, Forward and Contents in the
  title bar (Back and Forward also step through the gallery and the search, with its words), the page
  scrolls with the wheel; links and item icons open their pages; item tooltips are the game's.
- The page and the tree are clipped to their panels (`DrawContext::with_scissor`, GuideME's scissor): a line, a
  picture, a recipe or a scene scrolled half out shows its half, and only the shown part takes clicks.
- **Scenes** are drawn by Sunrise's `DrawContext::draw_scene` (real block models): **drag to turn** (yaw and pitch),
  **right-drag to move**, **scroll over one to zoom**, and the corner buttons zoom in, zoom out and reset the view
  (the hint sits under the box). Hovering a block outlines it and shows its tooltip; a click opens its page.
- **R / U** over an item in a guide: JEI's recipes or uses for it (JEI takes the request, `api::take_recipe_request`).
- **Search** (title bar): every guide's pages by their words, titles first, each with its mod and the text around
  the match. Type, arrows and Enter or click; Home and Esc as on the main menu.
- Item tooltips get "Press W for the guide" on items with a page.

## Rust API (optional): `guideme::api`

With the dependency above, inside `mod_api::if_installed!(host, guideme, { ... })`:
`has_page(item_id) -> bool`, `open_item(item_id) -> bool` (over the open screen), `open_page(namespace,
Some("page.md") | None) -> bool` (its own screen, next frame), `is_open() -> bool`.

## Tested in game

W over the crafting table in the inventory opens its page; headings, bold/italic/code, links, item links, lists,
tables, `<RecipeFor>`, `<ItemImage>`/`<BlockImage>` rows; the navigation tree (click Furnace); scroll; the house
scene from `.snbt` (drawn with real models) and a drag that turned it; `/guideme jeidemo` on its own screen; Spanish
(title, Volver/Índice, the `_es_es` page). Unit tests (`src/tests.rs`): front matter, links, Markdown, SNBT.

## Workarounds kept, and why (mod API gaps)

- **An overlay over container screens**: `mod_screen_open` replaces the open screen and runs its close cleanup (a
  container's menu closes with it), and there is no way back to it, so W draws the guide in `screen_render_post`
  over that screen and takes its input in the `screen_*_pre` hooks. Over the world (`/guideme`) it is a real mod
  screen.
- **Entities in scenes**: not an API gap (Sunrise's `Scene` holds `SceneEntity` and `SceneParticle`); this port
  doesn't parse GuideME's `<Entity>` tag yet, as no guide page here uses one.
- **Scene annotations** are drawn over the scene, always on top (as GuideME's `alwaysOnTop`): the API draws the
  scene but hands back neither its matrix nor its depth, so the marks are placed with `SceneView`'s documented
  transform (Sunrise's `scene_matrix`, the same since Dev 2026-11-24) and can't be hidden behind blocks.
- **Block entities in scenes** draw only for mod block entities the scene names (`SceneBlockEntity`); structure
  SNBT block-entity data is not read.
