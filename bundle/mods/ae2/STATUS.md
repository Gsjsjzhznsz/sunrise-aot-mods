# AE2 on Sunrise: status

## Current performance pass (public Dev 814d486)

The reference is AE2 15.4.15 at 3fcf44f on sdk-814d486, pinned to Sunrise Dev 2026-12-02
and SDK 814d486a73389a36d02a4e5b1e04e43edd13a439. The budget is at most 0.1 ms added per
client frame and server tick, with no AE2-attributable normal-play hitch over 1 ms.

The Windows rig uses an Intel Core i9-10850K (10 cores, 20 threads), a GeForce RTX 5070 Ti,
and 32 GiB RAM. The comparison used copies of AE2Cffe2, all audio muted, with 12 render
chunks, 8 simulation chunks and 637 loaded chunks. The configured 1280 × 720 produced a
2240 × 1260 render surface at the rig's Windows scale. The runs shared camera settings
for idle and used the same two camera passes for movement. Missing AE2 blocks in the
baseline change the scene and the work the engine performs. AE2 self-timing measures
hooks and excludes engine overhead outside them.

### Current evidence

- The reference packed on the Linux VM against the public SDK.
- The candidate removes a block-ID allocation from device runs and combines the position and
  idle-cable reads. It caches the six cable-part keys used by the idle check and only tracks
  first-tick diagnostics when debug logging is enabled.
- A regression reproduced an old sleep deadline suppressing ticks after a world clock
  restarted. The scheduler now resets on server stop and discards a new block entity's
  predecessor's deadline on load. The regression passed after the fix. The Linux VM
  all-targets check and all 291 JEI-enabled unit tests passed.
- The candidate passed the Git-backed Linux release-mode check for its current version
  and the package fit check for 814d486. Its optional GuideME 0.1.6 integration compiled
  on the VM.
- The no-mod Windows run used the public Dev client and the copied rig at (2.5, 65, 37.5),
  yaw 180, pitch 20. Idle frame CPU means were 0.595, 0.561 and 0.578 ms. The respective
  tick-query means were 3.6, 3.4 and 3.6 ms. The two camera passes measured 1.628 and
  1.577 ms frame CPU and about 3.27 ms per tick. These are whole-game baseline values.
- Launcher 1.3.11 compiled the exact reference twice and rejected output verification
  before the game started, even with JEI disabled in the profile. The retained DLL
  carries the matching built-in SDK JEI stamp. The verifier's dependency identity
  lookup only includes external mods. The exact Windows integration and release remain
  blocked on a launcher fix.
### Core-only Windows diagnostics (2026-12-03)

Both diagnostic packages passed native verification with the optional JEI dependency
omitted from their test manifests. The reference used 3fcf44f and the scheduler candidate
used 5ceb9ee. Each package and the no-mod baseline ran once. The release package retains
JEI and still requires its own Windows integration run.

| Whole-game means, ms | Baseline | Reference | Scheduler candidate |
|---|---:|---:|---:|
| Idle frame CPU | 0.578 | 0.924 | 1.254 |
| Idle server tick | 3.533 | 5.267 | 6.267 |
| Moving frame CPU | 1.602 | 2.435 | 2.830 |
| Moving server tick | 3.268 | 4.920 | 5.997 |
| Active grid frame CPU | — | 2.633 | 2.639 |
| Server tick query after the active pass | — | 5.2 | 5.8 |

| Idle AE2 hook timing, ms | Reference mean / worst | Scheduler candidate mean / worst |
|---|---:|---:|
| Client frame | 0.01353 / 0.0826 | 0.02219 / 0.2145 |
| Server tick | 0.08204 / 0.2803 | 0.10112 / 0.4042 |

The candidate missed the 0.1 ms idle server hook target and stayed within the idle
client hook target on average. Idle hook timing used 46 and 32 complete 1,000-frame
windows for the reference and candidate respectively, and five complete 200-tick
windows each. Whole-game deltas exceeded 0.1 ms. The single runs, different baseline
scene and inspector timing overhead limit attribution. The two 8-second camera passes
provided about 480 frames, so they could not resolve a separate 1,000-frame hook window
or establish the 1 ms normal-play hitch target. The active grid pass also lacked an
isolated hook timing window and a comparable no-mod grid.

Both packages transferred cobblestone to the output chest by the first five-tick
poll. After 800 idle ticks, both transferred new oak by the 25-tick poll and retained
all eight oak after save and reload. After reloading, the reference transferred newly
inserted granite by the 30-tick poll and the candidate by the five-tick poll. Poll counts
exclude command overhead and establish transfer and wake behavior at the sampled times.

## Historical performance (2026-11-29, earlier pin 54595dff31)

The 0.020 ms/frame and 0.21–0.25 ms/tick figures below predate the tick scheduler
and the public Dev 814d486 rebase. At that time the measured server average exceeded budget.

### Method

- World `AE2Cffe2`, a test rig: energy cell, drive, terminal, storage bus, monitor, wireless access point,
  vibration chamber, cables and cable bus cells with parts. Measured from (2.5, 65, 37.5), looking at the rig.
- The world has about 80-110 item entities left over from tests, and about 820 entities in all.
- Offscreen, fully muted, peaceful, day and time frozen. Debug logging off (no `ae2-debug` file), as players run it.
- **AE2's own time:** `perf.rs` (only with `AE2_PERF` in the game's environment). It times every AE2 hook and
  writes `ae2-perf.log` every 1000 frames and every 200 server ticks: mean and worst per frame or tick, plus each
  hook's and each part's share.
  - This is the number used for the budget. The machine runs other sessions' builds and games, so with/without
    wall-clock times vary more than the budget itself (below).
- **With vs without AE2:**
  - `sunrise-ctl bench 8` (twice) and `/tick query` (MSPT).
  - Profile `ae2b264` (AE2 + Jade) against `ae2b264base` (Jade alone), the same world copied in.

### Results (2026-11-29, pin 54595dff31)

| | AE2's own time, mean | worst | budget |
|---|---|---|---|
| Client, per frame | 0.020 ms | 0.05 ms | met |
| Server, per tick | 0.21-0.25 ms | 0.5-0.65 ms | over (mean) |

| With vs without, same world | without AE2 | with AE2 |
|---|---|---|
| Frame CPU (bench 8) | 2.1 ms | 4.1 ms |
| Server tick (`/tick query`) | 19.0 ms | 25.6 ms |

- The with/without gap is mostly the engine drawing and ticking AE2's blocks, which are air without the mod.
  - AE2's own hooks are 0.02 ms of that frame.
  - Server-tick noise between baseline runs alone was 19-23 ms.
- Startup is a real cost (game log, same machine and pin):

  | | without AE2 | with AE2 |
  |---|---|---|
  | Resources loaded | 21.5 s | 36.1 s (`load items` 20.8 s → 32.3 s) |
  | Block states | 35,723 | 148,810 |
  | Player in the world (`wait-ready`) | 29 s | 85-116 s |

  - Most of the added block states likely come from the generated `hz_fcb_*`/`hz_fcl_*` helper blocks: 653 and 64
    of them showed up ticking. They stand in for APIs Sunrise lacks.
  - The two worlds didn't open the same way: without AE2 the game first shows the missing-mod screen. So only the
    resource lines compare like for like.
  - Cutting the helper blocks is follow-up work.

### Server tick breakdown (per tick, the latest run)

- Block entity ticks, 0.13 ms for 3 ticking block entities:
  - The cable bus cell with two parts: 0.05 ms, of which the parts' own ticks are 0.023 ms.
  - Copying each block entity's fields for the tick: about 0.01 ms each.
- Item entities in the world: 0.03 ms (about 110 items).
- Level tick: 0.04 ms, the networks' pass 0.01 ms of that.

### Fixed in this pass

- `util::debug` looked up the `ae2-debug` file on every log line, a file system call per line on hot paths.
  It now checks at most every 2 s.
- No per-tick log lines. `ticks_on` no longer allocates a name on every call.
- Tiny TNT scanned every entity's tags once a second: 1.4 ms spikes, 0.07 ms per tick on average.
  A primed tiny TNT is now taken up on its own entity tick: 0.001 ms.
- Item entities: the transform check reads the item in place, and an item that starts no recipe is looked at again
  20 ticks later (0.11 ms down to 0.03 ms).
- Cable bus cells: arms and light are kept while no AE2 block changed and no network was rebuilt (at most 4 ticks).
  Parts and facades keep their draw like plain cables (monitors excepted).
- Worst tick went from 2.3-2.7 ms (Tiny TNT scan, plus the network pass every second) down to 0.5-0.65 ms.

### What still needed work at the time

The port ticks every device and every part every tick: a field copy, about 30 checks, the cell's looks. Java's AE2
puts idle grid nodes to sleep (`TickRates`, `TickingRequest.sleep`). Doing the same here is the remaining work:
- a sleep or tick-rate per device and part;
- one copy of the fields instead of two.

That is a design change across `devices.rs`, `bus.rs` and `parts.rs`, not a tweak. Until it lands, a base with many
devices costs about 0.03-0.05 ms per ticking device per tick.
