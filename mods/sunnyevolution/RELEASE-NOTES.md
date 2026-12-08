# Sunny Evolution 0.1.0-alpha.1

Tested code revision `a1e251bdd707806fed3dd8e21b2a2e21106257f0` on Sunrise Dev `814d486`.
The alpha uses that gameplay source and the exact Dev pin. Its package version and documentation have been updated.

## Windows performance

Tests ran on an Intel Core i9-10850K and GeForce RTX 5070 Ti with Vulkan at 2240 × 1260. The idle rig contained one of each of the 46 mod blocks. Each row uses three eight-second frame captures and a 30-second server profile. The modded rounds used a copy of the baseline save and the same camera position and graphics settings.

| Test | Mean client frame | Mean server tick |
| --- | ---: | ---: |
| Dev without Sunny Evolution | 0.597 ms | 2.666 ms |
| Prior SDK-migrated build with 46 idle blocks | 1.414 ms | 3.547 ms |
| Candidate with no Sunny Evolution blocks placed | 0.887 ms | 3.659 ms |
| Candidate with 46 idle blocks | 1.504 ms | 3.562 ms |
| Observed idle-rig increase over Dev without Sunny Evolution | **0.907 ms** | **0.896 ms** |

Both increases exceeded the 0.10 ms targets. Engine draw-list building and block-entity work accounted for part of the difference. The code changes remove recurring diagnostic allocations, skip reactor queries when no cores are visible and avoid cloning the Warden's HUD state. The matched reference showed no clear overall speedup from these changes.

The worst candidate fly-past frame was 7.94 ms and the worst return frame was 5.76 ms. The corresponding no-mod maxima were 6.03 ms and 8.51 ms. The traces did not isolate which hitches Sunny Evolution caused, so the 1 ms attributable-hitch target remains unverified.

## Eclipse Warden

The test observed all fourteen crystals, summoning, entry into active combat, shield changes, player-inflicted defeat, XP orbs and the drake heart. The defeated state persisted after closing and reopening the world. The combat checks sampled Normal difficulty. The test accelerated the final damage sequence with a temporary player attack attribute.

In a separate test, an administrator's `/setblock` deletion of an undefeated centre crystal removed the block and left an orphaned Warden entity.

## Release limitations

- The dedicated chestpiece slot still depends on Sunrise's extra equipment slot. The chestpiece works in the normal armour slot.
- The tested public Windows launcher built the package but omitted the bundled `sunrise_controllers`, `sunrise_video_plus` and `geckolib` content folders. For the verified workaround, make a private copy of the generated native build and restore just those missing subfolders from `sunrise-native-mods/` in the installed public Dev `814d486` into the same directory of the copy. Start the game from the copy with that Dev's resources. A normal launcher install remains unverified.
- The first registry release requires registration of the public repository. The local release-mode check and Dev compatibility check passed.
