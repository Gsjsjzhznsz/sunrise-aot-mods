# Backpack performance and release status

Backpack 2.6.18 targets Minecraft 26.3 on public Sunrise Dev `dev-2026-12-02-814d486` with SDK `814d486a73389a36d02a4e5b1e04e43edd13a439`. The target is at most 0.1 ms of added time per client frame and per server tick, with no Backpack-attributable normal-play hitch over 1 ms.

## Measurements

The December 3 Windows run used a Core i9-10850K, GeForce RTX 5070 Ti and 31.8 GiB RAM. The muted, offscreen single-player worlds shared seed 424242, peaceful difficulty, fixed clear noon, render distance 8 and simulation distance 5. The candidate was built from the verified test package as `native-814d486-a6a400fdbd14`. The launcher initially omitted the exported packages for controllers, Video Plus and GeckoLib. Restoring those three folders from the public Dev build let the native client start.

| Workload | Client baseline → Backpack | Server baseline → Backpack |
| --- | ---: | ---: |
| Idle, third-person view, worn bag in modded arm | 0.883 → 1.035 ms CPU/frame (+0.152) | 2.039 → 2.453 ms/tick (+0.414) |
| Inventory, steady samples | 1.631 → 1.928 ms CPU/frame (+0.297) | 1.923 → 2.366 ms/tick (+0.443) |
| Walking and eight paired item pickups | 1.086 → 1.295 ms CPU/frame (+0.209), mean of sampled medians | 2.176 → 2.685 ms/tick (+0.508) |

Idle used three 12-second repetitions at 120 FPS. Inventory used the last two repetitions near 30 FPS because the first transitioned between frame rates. Server values are averages of the reported MSPT health samples. The walking and pickup arm used a separate matched capture for each build and verified all 40 cobblestone and 24 dirt arrived at their intended destinations.

The separate debug run averaged 0.0174 ms per client frame and 0.0053 ms per server tick across 16 frame and three tick windows of 400 samples each. The largest measured slice was 0.2160 ms on the client and 0.2998 ms on the server. The tested auto-pickup workload used a marked, worn 90-slot bag that started empty. The scoped samples meet the hook budget. The end-to-end deltas exceed the 0.1 ms target and remain unattributed. Those comparisons include the engine, OS scheduling and work outside the mod's meter. They do not establish the end-to-end budget or rule out unmeasured hitches.

The November 29 work on older Dev builds reported Backpack hook averages of 0.0002–0.002 ms per client frame and 0.01–0.05 ms per server tick, with sampled maxima of 0.05 ms and 0.26 ms outside pickup. Repeated in-game frame benchmarks varied by 0.6 ms with the same build. Pickup samples of 270–355 ms included a synchronous diagnostic write and an extra inventory read inside the timed hook. These historical results cannot establish the current budget or the cost of normal pickup.

The profiling candidate removes that pickup diagnostic and extra read. The inventory merge, item-entity extraction and 400-sample hook reports are still exercised by the same code paths. The meter samples selected hooks and the worn model. Whole-frame and whole-tick comparisons also include dispatch overhead and work outside those samples. Periodic meter output can still affect a run, so collect the whole-engine comparison with `BACKPACK_DEBUG` unset.

## Windows retest plan

1. Prepare two separate, fully muted offscreen profiles on the public Dev release. Use the same seed (424242), fixed daytime, clear weather, peaceful difficulty, render distance 8, camera, resolution and frame cap. Use one game at a time and wait for chunk streaming before each sample. Record the effective display and simulation settings.
2. Without Backpack, and then with only the candidate installed, repeat `sunrise-ctl bench 12 raw` three times per workload. Capture integrated-server tick spans with `sunrise-ctl trace` on both sides. Use idle standing, inventory interaction and a repeatable short move and pickup sequence. Use a worn backpack in the modded idle run, and an equivalent ordinary inventory and pickup sequence for the baseline. Compare means, tails and repeat-to-repeat spread.
3. For a separate Backpack-only run with `BACKPACK_DEBUG` set, collect 400-sample hook summaries while idle with a worn bag, walking with the worn layer visible, opening bags, interacting with the workbench, and repeatedly collecting marked and unmarked items. Cover a populated 90-slot bag and record the pickup count and worst timed tick. Cold chunk loads and world saves should be identified separately from normal-play hitches.
4. Run `tests/ingame.sh` and its `reload` case on the candidate with the meter disabled. Use a separate saved world for the feature run. Check worn auto-pickup, save/reload, workbench crafting, dyed and resized bags, and ender chest access. Capture the five listing views with `tests/screenshots.sh`, checking each image for the intended screen and content.

Backpack has no ticking blocks. A worn, closed bag tests its idle case. The first comparison covers a single player in an integrated server. It does not establish performance for multiplayer or for a heavily modded world. Report unresolved timing differences if repeat-to-repeat spread is larger than the budget.

## Release gates

- The current candidate passed 39 of 41 gameplay checks, including filtered pickup, rename, workbench crafting and death drops. The intelligent workbench's `s` recipe save and `c` clear checks failed. The separate reload check passed (1 of 1). Retest both hotkeys on the next candidate.
- On the Linux VM, the SDK passed all-targets checking and 8 unit tests. The native test package built from the profiling candidate has SHA-256 `1bb1cbe1374626dabed6f932bc5d1abeb5c89cc87417e258e248f03c5a12ac09`. The test package requires local native-code trust. The release workflow signs the publication artifacts.
- Linux `cargo sunrise-mod check --release v2.6.18` passed. The SDK built the page archive with all five screenshots from the tested candidate. The capture was repeated with chat and tutorials hidden and the toasts given time to clear.
- LGPL-3.0 license and upstream attribution are in the repository. Known feature gaps include the original configuration screen and NEI workbench recipe transfer.

### Repository and registry

The public GitHub lookup for `Joeypc6/Backpack-Sunrise` returned 404, and the checkout has no remote. The 80 repository registrations in Sunrise's registry had zero entries for that repository on December 3. First release eligibility requires a public repository and merged registration.
