# GuideME for Sunrise: status

Working copy: this folder (source of truth). Repo: Joeypc6/GuideME-Sunrise (public, LGPL-3.0).

## Registry

- Registered 2026-11-26: sunrise-mods#581 (issue) / #582 (registration PR, merged 06:54 UTC).
- 0.1.1 (Dev f8aa80e): release PR sunrise-mods#585, merged 07:10 UTC. Fits Dev ebd2d22, 3d34bbe and f8aa80e only.
- Release flow: bump `version` in `sunrise-mod.toml` and `Cargo.toml`, commit, tag `v<version>`, push the tag: the
  `Sunrise release` workflow builds, attests and releases; the registry bot opens the "Publish UpatDB0g <version>"
  PR on sunrise-mods. Needs the user's OK before tagging.

## 0.1.2 (in progress, not released)

- Pinned to Dev 2026-11-26 ba1f24e (like HNN; AE2 asked).
- Pictures drawn straight from `assets/<ns>/ae2guide/` with `GuiCanvas::texture` (sizes from the PNG header):
  no copy under `textures/gui/` needed, no 256x256 cap.
- Scene annotations (`<BoxAnnotation>`, `<LineAnnotation>`, `<DiamondAnnotation>`) drawn over scenes with their
  text as tooltips; 27 AE2 pages use them. Placed with `SceneView`'s documented transform (`view::scene_point`,
  unit-tested against Sunrise's `scene_matrix`), always on top (no scene depth from the API).
- Unit tests: `src/tests.rs` (annotations, scene_point, PNG header added).

## Next

- Build + unit tests on ba1f24e: done 2026-11-26 (11/11). Next builds: `bash Z:/AE2Converter-build/buildq/run.sh guideme
  Z:/AE2Converter-build/pin-guideme.sh` in the background (the queue appends the slot).
- Home (main menu: search + gallery of every mod with a guide; `/guideme`, W over an empty inventory spot, Home
  button): `guideme-0.1.2-home.smod`, sha256 af23ccb1354623adc3c778fc5d7b1ca53396163a2f28130a2e6556c2c7c11f8d (includes the auto-link fix); 15 unit tests;
  TESTS.md steps 8-9. Not yet tried in game.
- Round 2 (2026-11-26): the auto-link build deadlocked the game on opening a page (guide lookup re-locked GUIDES
  during the draw); fixed with `book::page_in` over the guides in hand. Fixed build `guideme-0.1.2-autolink2.smod`,
  sha256 5299e730afd353ee1e66ef6fbd76bb5c6bbbf6cc760c4ae18c2dded0fe0f2aa5, for round 3.
- In-game round 1 (old build): steps 1, 2, 4, 5 passed 2026-11-26. Round 2 build (auto-links + no-guide message): `guideme-0.1.2-autolink.smod`, sha256 028abdb49e2bf2a77bd2be7f283ae98abdd3ffc2000723f41acd6f6c3df3890f, copied to shared-test-mods as guideme-0.1.2.smod; steps in shared-test-mods/TESTS.md (6, 7 new). Old steps (.smod
  sha256 deccbe56…d26c). Test world: day, no time, peaceful, heal. Steps:
  1. `/guideme ae2 example-setups/pipe-subnet.md`: the page opens on GuideME's own screen; its scene (import
     storage pipe) draws with grey boxes around parts. Hover a box: its text shows as a tooltip. Drag the scene:
     boxes stay on their blocks while it turns; scroll over it: they zoom with it. Screenshot.
  2. `/guideme ae2 ae2-mechanics/channels.md` (65 annotations: boxes, lines, diamonds): scroll down to the
     first scenes; lines and diamonds sit on the cables, and are cut at the scene's box when scrolled half out.
  3. `/guideme tconstruct fantastic_foundry/blazing_blood/carry.md`: the picture `carry_blaze.png` shows (atlas
     fallback, `textures/gui/guide/book/`), not `[ ]`. Also `.../piglin_bartering.md` (`bartering.png`).
  4. W over an AE2 item in the inventory (ME Drive): the guide opens as an overlay; the navigation tree and page
     are clipped to their panels (with_scissor); Backspace / W close as before.
  5. `/guideme` alone opens the first guide's start page (executes_client path); `/guideme nosuchns` does nothing.
  Pass: all five; then the coordinator asks the user for the release OK, and I send the UPLOAD REQUEST.
- Ask for the release OK via the coordinator (`QUESTION GuideME | ... | options + recommendation`), never the
  user directly. With the OK: commit locally, then `UPLOAD REQUEST GuideME | push + tag v0.1.2 | Joeypc6/GuideME-Sunrise main | <notes file>`
  to the coordinator (nested sessions never push, tag, release or post; `cargo sunrise-mod release` pushes). Then
  follow the registry PR to merge. Builds go through buildq (no messages).

## 2026-11-27
- Round (af23ccb1): no deadlock, No-guide message, Home, search, Enter, HNN auto-links pass; W-to-Home not visually confirmed (shared-game collision).
- fd7f09a: inline pictures ![alt](src) draw in the line. Build guideme-0.1.2-inlineimg.smod sha256 f3cd03215fca2d190a5cf78482c62e85f1307026c7d64dcb6a7151bb76e0cc3b, in shared-test-mods for the next game build. Release waits on the user.

- 2026-11-27 evening: own profile guideme-test (socket game-control-guideme.json, build via Z:/AE2Converter-build/guideme-native.sh). Front-block pick, U, scene +/-/reset and right-drag pan PASS there. Outline clip fix built after the test (not seen in game).
- Search (d108db9) and the mod-name fix PASS on guideme-test (with AE2 7cba74b loaded); outline one pixel and cut to the scene box PASS. Build guideme-0.1.2-search.smod sha256 49a9aed1....
- Main-base repin (when MOVE-TO-MAIN.md says go; it says WAIT now): SceneBlockEntity::new takes the block state (vocab change). view.rs: scene_entity(s, pos, state: mod_api::BlockState) -> SceneBlockEntity::new(id, state, fields); caller scene_entity(s, *p, st). JEI session packed a patched copy: Z:/AE2Converter-build/tmp/main/guideme-main (main-mods/guideme.smod, pin 8378c721).
- 2026-11-28: main-base a910d8a packed on Sunrise main pin 36b5ffe5f0 (main-mods/guideme.smod, sha256 0fe3cc02...). Own profile guideme-main (native-36b5ffe-92c18f245d53): Home, filter, Enter into Sunny Lyrics guide PASS.
- 2026-11-28 evening: main-base b328da1 on pin cffe922e60 packed into main-mods (guideme.smod sha256 b0c76f15...); load test on own profile guideme-cffe: Powah guide opens and navigates, 0 panics. The 5-mod build (guideme, jei, ae2, jade, powah; native-cffe922-ccec6ef9219e) exits -1 before loading: not yet isolated (build paused while the user plays).

## Parity with Java GuideME (2026-11-28)

Counted per feature of the Java GuideME (and its AE2 guide tags); "code" = written and unit-tested only, not yet seen in game.

| Feature | State |
|---|---|
| Markdown: headings, bold/italic/code, links, lists, quotes, code blocks, tables, rules | done |
| Front matter + index (navigation, item_ids, categories, requires), IfMods | done |
| Navigation tree, page scrolling, clipping | done |
| Back | done (main 54595dff31, 2026-11-28 23:45); Back after a search result returns to the search: unit test |
| Forward | done (main 54595dff31: Back then Forward in game) |
| Full-text search | done |
| Item links, tooltips, auto-links | done |
| Recipes as slots (RecipeFor, Recipe, mod recipe types) | done |
| ItemImage, BlockImage, ItemIcon, Row, Column, ItemGrid | done |
| Pictures (block, inline), FloatingImage | done; FloatingImage (as a block picture): unit test |
| SubPages, CategoryIndex | done |
| GameScene, ImportStructure, Block, IsometricCamera, zoom | done; `zoom` sizes the box as in Java (box ~ extent x zoom up to page width), seen on main |
| Scene annotations Box, Line, Diamond | done; BlockAnnotation: done (main, outline box in game) |
| Scene rotate, zoom, pan, reset, hover outline, click to page | done |
| Block entities in scenes (mod renderers) | done |
| Items placed in blocks, scene clock (particles, animate ticks) | done: clock (campfire flames, smoke, sparks) seen on main; particles keep their screen size when the scene zooms out (Sunrise renders them so); items in blocks unit-tested |
| Scene Entity (living mobs) | done (cow in the living-scenes page, main) |
| Scene animation (At, Lerp, MovingItem) | done on main: the scene plays on repeat (furnace front and flames change over the period); the lit furnace face is hard to see at the default angle; GuideME extension |
| KeyBind, PlayerName, CommandLink | done on main: KeyBind shows "Space", CommandLink runs /time set day and closes the guide (fixed: closes its own screen too); PlayerName shows "you" (no client name API) |
| W hotkey, /guideme command, Home gallery | done |
| R/U to JEI | done on Dev; main retest pending |
| Translations (pages + UI, en/de/es) | done |
| Guide book items (Java's per-guide item) | done in 0.1.3: `guideme:guide`, one per guide in the GuideME creative tab, use opens the guide; tested on Dev ba1f24e and main 54595dff31 (2026-11-29) |
| Live reload / dev tools | not ported (developer only) |

24 rows: 23 seen working in game or covered by unit tests (96%); 1 not ported by design (live reload, a
page-author tool), so 100% of the player-facing rows.

### Performance (main 54595dff31, offscreen 3840x2160, GuideME alone, 2026-11-28 23:45)
- No server hooks: 0 ms per server tick. In play with the guide closed the only per-frame work is `render_frame_pre`
  (two empty takes): bench 8 s, 585 fps, CPU avg 1.67 ms, p99 3.36 ms, tick phase 0.041 ms (vanilla level).
- Guide open on the living-scenes page (entity, particles, animation): about +1 ms per frame, a screen not play.
  The first frame after opening had a 31 ms max (page layout + textures); later benches no spike.
