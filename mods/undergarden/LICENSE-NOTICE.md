# Licence provenance — The Undergarden port

**The port is MIT (rank 0, permissive).** It is local-only until the maintainer approves
publishing (`ARCHITECTURE.md` §8); MIT makes publication possible, it does not grant it.

## Where the licence was read

| Evidence | What it says |
|---|---|
| `The_Undergarden-1.21.1-0.9.6.jar`, `META-INF/neoforge.mods.toml:4` | `license = "MIT"` |
| the same file, `[[mods]]` | `modId = "undergarden"`, `version = "0.9.6"`, `authors = "quek"`, `displayName = "The Undergarden"` |
| the jar, every entry | **no** `LICENSE`, `LICENCE`, `COPYING` or `NOTICE` file is shipped inside it |
| the upstream source of that jar: branch **`1.21`**, commit **`6d7f02deab3e2ad44692f7edf2dea1cca3ba747f`** (2026-04-02, `version bump`; its `gradle.properties` reads `undergarden_version=0.9.6`, `minecraft_version=1.21.1`) | root **`LICENSE`** — `MIT License`, **`Copyright (c) 2019 quek`**, 1,061 B, full MIT text; added in the 2019 initial commit and never modified or removed on this branch |
| the same commit, `src/main/resources/META-INF/neoforge.mods.toml` | `license = "MIT"` |
| the same commit, root listing and its 4,124-path tree | no `ASSET_LICENSE`, `COPYING`, `NOTICE` or other carve-out — the one root `LICENSE` covers the whole repository, `assets/` and `data/` included |
| `ports/_shared/licence-precheck.csv` row `undergarden` | `MIT`, rank 0, `permissive`, reviewable |

**The repository's default branch is not the source of this port.** `26.1` (head
`d901b87095e6816fa8f83d6c404fde0138b9da4a`, mod 0.9.8 for Minecraft 26.1.2) has **no** `LICENSE`
file: it was deleted in commit `f4427753` ("update readme", **2026-06-16**), two months **after**
0.9.6 shipped on 2026-04-02. That branch still declares `license = "MIT"` in its own
`neoforge.mods.toml`, and the deletion happened on a later line, so it does not reach the 1.21.1
release this port carries. **No `ASSET_LICENSE` or art carve-out exists at either ref** — unlike
Twilight Forest's CC-BY-NC-SA assets or MineColonies' ARR art.

`python3 ports/tools/audit_licences.py --mod undergarden` reads the jar and records the same
string. `ports/_shared/source-map/atm10-sources.csv` still says `LicenseRef-All-Rights-Reserved`
for this mod — the jar wins over the catalogue (ruling 2026-11-09), so the row is MIT. The Modrinth
project field says the same ARR value with **no licence text** (`name: ""`, `url: null`); the
project record was last modified **2026-08-24**, after 0.9.6 shipped, and it contradicts the
author's own `neoforge.mods.toml` at both refs and the `1.21` `LICENSE`.

**The copyright line is the upstream notice, verbatim.** This port's `LICENSE` is the upstream file's
MIT text with its own line unchanged — **`Copyright (c) 2019 quek`** — because MIT requires *that*
notice to travel with copies, not a paraphrase. The jar names the same author (`authors = "quek"`).
The port's own changes are covered by the same MIT grant; the upstream year and holder are not
altered, and none is invented.

## What is carried, and under which licence

Every file under `assets/undergarden/` and `data/undergarden/` is the mod's own content (textures,
models, blockstates, loot tables, worldgen JSON, structure templates), taken from the jar the
mod ships and redistributed here under the MIT licence the jar declares. The Rust source in
`src/` is a clean-room rewrite written for this port from the mod's observed behaviour — no
decompiled code, no translated Java. `notes.md` records the analysis sources.

## If the maintainers want a different arrangement

The port is one `.hmod`: `horizon-mod.toml`, `src/`, `assets/`, `data/`, this notice and
`LICENSE`. Removing the mod's content leaves the Rust side, which is this campaign's own work.
