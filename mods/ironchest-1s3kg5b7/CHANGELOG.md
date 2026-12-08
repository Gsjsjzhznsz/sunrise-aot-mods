# 7.0.0-alpha.2

Iron Chests now rejects in-place upgrades on locked containers before moving
any items. A wooden double chest cannot be upgraded while either half is
locked. This applies even if the player has the key. Unlocked upgrades
still preserve their inventory.

The Survival regression covers a locked single chest, an unlocked half
paired with a locked half, and a successful upgrade after unlocking.
This prerelease targets Sunrise Dev 814d486.

# 7.0.0-alpha.1

First public alpha for Minecraft 26.3 on Sunrise Dev `dev-2026-12-02-814d486`.
Includes eleven chest tiers, seventeen in-place upgrades, tier-sized inventories,
and Crystal Chests that show their contents. The playable code and resources
match the source tested in the standalone Dev 814d486 run.

## Verification

- The standalone gameplay suite passed 68 of 69 checks. A focused rerun of the
  DirtChest drop confirmed that mining it drops exactly one chest and no book.
- Save/reload passed all six checks, covering contents, facing and crystal-chest
  displays. The exact test package opened a 54-slot Iron Chest.
- The project gallery uses captures of the actual chests rendered in Sunrise.

## Performance and compatibility

| Workload | Added client CPU time per frame | Added server time per tick |
| --- | ---: | ---: |
| Idle stockroom with 12 chests and 4 idle hoppers | +0.262 ms | +0.241 ms |
| Walk and open/close route | +1.285 ms | +0.675 ms |

Normal-play p99 wall frame time rose by 1.565 ms. These are provisional results
from one matched Windows pair on a Core i9-10850K and RTX 5070 Ti. The offscreen
frame cap shifted between 60 and 30 FPS, and the timed routes ran for different
lengths. A mod-attributable hitch over 1 ms and the 0.1 ms targets remain
unverified.

Crystal item rotation is opt-in. The optional W guide includes English and
German pages, but its in-game interaction requires a compatible GuideME build.
Published GuideME 0.1.5 does not fit Dev 814d486. Cats that sit on chests can
block opening, while the vanilla cat goal does not select the modded chests.
Steel, silver and dark steel recipes require their corresponding ingots from
other mods.
