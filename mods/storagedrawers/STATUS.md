# Storage Drawers 2.3.0 verification

Target build: Sunrise Dev `dev-2026-12-02-814d486`, SDK
`814d486a73389a36d02a4e5b1e04e43edd13a439`.

- Linux VM at `0a54e21`: all-targets check, six unit tests and build passed.
- The pinned SDK tool built the native source package at `9765020` on the VM.
  It reports the package was made for Dev `814d486`. Test package SHA-256:
  `1acfc1088adc0d40325ed16d7dd4ff508e0e3798cef08bd8c7481751942b8575`.
- The release-mode check in the VM Git checkout requires at least one
  project-page screenshot.
- The drawer-only native build passed the launcher verifier. A native build
  with GuideME 0.1.5 compiled both mods, then launcher 1.3.11 rejected the
  SDK output before the game could start. The GuideME compatibility check
  remains open.
- The first Windows candidate passed 28 functional checks after the harness
  switched to authoritative teleport and waited for the client chunks. An
  independent game restart still returned five gold ingots from the same
  half drawer. Visual inspection exposed a missing drawer screen background,
  despite the screen opening. The drawer and framing table now use the SDK's
  logical GUI sprite identifiers and require a fresh visual check.

## Millisecond budget

Targets are at most 0.1 ms added per client frame and server tick and no
mod-attributable normal-play hitch over 1 ms.

The older unpublished `54595dff31` run reported 3.59 ms CPU per frame for
192 filled 2×2 drawers with three items, quantify text and status bars per
drawer, and 1.37 ms after replacing the wall with planks. The first plank
sample measured 3.28 ms. The 2.22 ms difference against the final sample is a
stress signal with substantial baseline drift. It gives no public-build
server-tick or normal-play hitch result.

The new paired test is staged for a Windows PC with a Core i9-10850K,
GeForce RTX 5070 Ti and 32 GB RAM. It uses fresh worlds with the same seed,
muted options, camera and chunk distances. `tests/perf.sh` records repeated
raw client benchmarks and integrated server captures for 32 idle and
192 stress-case drawers, plus movement beside the wall while four hoppers
are transferring. The baseline uses an oak plank wall and four vanilla
barrels for the hopper phase.

On `814d486`, a retained block-entity draw avoids rerunning the mod's
submission while its inputs match. The engine still visits visible drawer
entities and replays their retained item and geometry data every frame. The
current-build captures will show whether that work is over budget.

### First public-build pair

Windows offscreen at 1280 × 720 logical, 2240 × 1260 rendered at 175% scaling,
seed 814486, render and simulation distance 8. Compared the public executable
to the optimized native build
`native-814d486-e816414b8e07`, with the same built-in mods and matching
settings. The table reports client CPU means and server whole-tick wall time.
All units are milliseconds.

| Workload | Client baseline → drawers | Added client | Server baseline → drawers | Added server |
|---|---:|---:|---:|---:|
| 32 filled drawers, idle | 0.295 → 0.398 | +0.103 | 2.224 → 2.318 | +0.094 |
| Walk past 32 drawers while four hoppers feed them | 0.437 → 0.569 | +0.132 | 2.087 → 2.673 | +0.586 |
| 192 empty drawers | 0.265 → 0.332 | +0.067 | 2.084 → 2.188 | +0.104 |
| 192 filled drawers, stress | 0.265 → 0.670 | +0.405 | 2.084 → 2.589 | +0.505 |

The matched normal-play maximums were 2.080 → 2.223 ms client CPU and
2.565 → 3.319 ms server tick wall time. In the separate stationary hopper
window the client CPU maxima were 5.800 → 6.987 ms. The windows provide no
per-frame attribution for that difference.

Normal play spent 0.026 → 0.168 ms per tick in the server's block-entity
pass. Vanilla natural spawning also varied by +0.252 ms per tick in that
pair. Idle and stress increased the server block-entity pass by 0.001 and
0.002 ms per tick respectively. The client's block-entity geometry pass
was 0.002 ms per frame on the plank controls and 0.051 ms at 32 filled
drawers, 0.032 ms at 192 empty drawers, and 0.255 ms at 192 filled drawers.
The transfer probe confirmed 48 cobblestone in the monitored drawer's
fourth slot during the capture.

### Confirmation pair

The new candidate validates and updates the same decoded drawer during hopper
insertion. It also uses the logical atlas IDs for the two screen backgrounds.
Linux all-targets check, six unit tests, build and public Dev fit passed.
The Windows native build `native-814d486-f45ae8d232ac` was matched to the
package with SHA-256
`836d9a2065ae516c9c615f49a8bc8a601fec4aaca0d032893c562d1ae74d3a18`.
Natural spawning was disabled in both fresh worlds. Hardware, resolution,
distances, camera and transfer fixture matched the first pair.

| Workload | Added client CPU/frame | Added server wall/tick | Added server block-entity pass/tick |
|---|---:|---:|---:|
| 32 filled drawers, idle | +0.115 ms | +0.111 ms | +0.001 ms |
| Walking beside the wall with four active hoppers | +0.115 ms | +0.257 ms | +0.132 ms |
| Stationary bench with hoppers transferring | +0.108 ms | — | — |

During walking, maximum client CPU was 2.547 ms on the control and 2.464 ms
with drawers. Maximum server wall time was 1.558 and 2.220 ms respectively.
The stationary transfer CPU maxima were 5.790 and 5.829 ms. The differences
between these paired maxima were under 1 ms. The capture cannot attribute
every individual hitch.

The idle server block-entity span remains within budget. The active hopper
span remains over budget. Its before/after difference against the control
was +0.142 ms in the first pair and +0.132 ms in the confirmation pair.
Those pairs used different spawning rules and cannot isolate the
optimization's effect. The client geometry span still rose by 0.049 ms per
frame in both idle and walking captures. The published engine replays the
retained drawer geometry and items for visible blocks. The mod retains the
front items, counts, and status indicators.

The updated screenshots confirm that Upgrades and the Framing Table now
render their panels and slot art. The Linux release-mode check passed with
both screenshots declared in `page.toml`.

The confirmation smoke test passed 29 of 30 checks, and a separate restart
returned the same five gold ingots. Clicking moved the installed iron
upgrade between native slots. Multi-slot quick craft failed. With two gold
upgrades held, the right drag placed only one in the release slot when
started on a slot, and left both carried when started above the slots.
`tests/check_upgrade_menu.py` records the carried stack, actual menu slot
IDs and coordinates before and after the gesture.

The public client classifies slot IDs at or above `Creative::DISPLAY`
(900) as creative display cells during press and excludes them during drag
movement. The Upgrades screen reports its five slots as 100000–100004, so
the drag never reaches the menu's normal slot rules. The SDK provides
submission of a completed drag and cancellation, but cannot add a slot to
the live gesture and preview. Missing APIs has the exact evidence for
verification and duplicate search. These are disclosed limitations for the
first public alpha. Multi-slot drag and combined GuideME verification remain
open for a subsequent release.

### Focused retest on a public fix

After a public Sunrise build includes the native-menu input fix, use a
matching pinned Storage Drawers package and a disposable muted Windows
world in the reserved slot. With `CTL`, `SUNRISE_CONTROL` and `SHOTS`
set for that run, execute `bash tests/ingame.sh --upgrade-menu-only`.
The fixture moves the installed iron upgrade by click, then starts a
right drag on the first empty native slot and passes into the second.
Both slots must receive one gold upgrade and the cursor must be empty.
The menu snapshots, slot coordinates and clean screenshot go to `SHOTS`.
The focused Windows result and the separate GuideME compatibility check
remain open for a subsequent release.
