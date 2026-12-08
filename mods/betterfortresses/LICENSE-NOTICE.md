# Licence and provenance notice — YUNG's Better Nether Fortresses (Horizon port)

This port is **LGPL-3.0-only**, the same licence as the original mod. `LICENSE`
is the GNU Lesser General Public License v3.0 as the mod's jar ships it
(`LICENSE_YungsBetterNetherFortresses`), with the original copyright and the
port line added at the end; `COPYING` is the GNU GPL v3.0 text the LGPL
incorporates by reference. The repository carries the **complete corresponding
source** of the port: the carried content (`content/`), the hand patches
(`tools/apply_patches.py`), the checks and the harness (`tools/verify_content.py`,
`tools/e2e.sh`), and `notes.md`.

## Licence, as read from the mod's own files

| Source | Read |
|---|---|
| `YungsBetterNetherFortresses-1.21.1-NeoForge-3.1.5.jar` (`ports/_shared/licence-cache/betterfortresses-3.1.5.jar`, 609,639 B, SHA-1 `4061ece2141475227646649046fc14c2da505922` = ATM10's `modrinthHash`, SHA-256 `5450a64a7036237f449496837e08f3e5b3aa1d7974a10df43944172def75d8ff`) | `META-INF/neoforge.mods.toml`: **`license="LGPLv3"`**, `authors="YUNGNICKYOUNG, Acarii"`, `modId="betterfortresses"`, version `1.21.1-NeoForge-3.1.5` |
| The same jar | `LICENSE_YungsBetterNetherFortresses` — the full GNU **LGPL v3** text (165 lines, 7,650 B), the mod's own copy |
| `ports/_shared/source-map/atm10-sources.csv` | `betterfortresses … LGPL-3.0-only … rank 1 (copyleft)`, repo `YUNG-GANG/YUNGs-Better-Fortresses` |

The jar was fetched from Modrinth project `Z2mXHnxP`
(`yungs-better-nether-fortresses`), version `iopJiJQp`, file
`YungsBetterNetherFortresses-1.21.1-NeoForge-3.1.5.jar`; its SHA-1 equals the
pack record in `ports/_shared/licence-cache/atm10-modlist.json` exactly, so this
is the ATM10 jar, not a fallback. The jar stays in
`ports/_shared/licence-cache/` as evidence.

**Local-only until the maintainer approves publishing.** If published, it goes
out under LGPL-3.0 with this complete corresponding source and the copyright
notices above.

## Content

| What | Where it comes from |
|---|---|
| `content/assets/betterfortresses/lang/{en_us,ru_ru,uk_ua}.json` | the jar, verbatim |
| `content/data/betterfortresses/worldgen/{structure,structure_set,template_pool,processor_list}` (18 files) | the jar, upgraded by `horizon-port-pack carry` to 26.3 (`{"Name","Properties"}` block states → `{"id","properties"}` in the processor list) |
| `content/data/betterfortresses/structure/**` (169 NBT templates) | the jar, byte-identical except the one `minecraft:chain` rename (`halls/room/better_portals.nbt`) |
| `content/data/betterfortresses/loot_table/chests/*` (9) | the jar, upgraded to 26.3's loot shape |
| `content/data/betterfortresses/tags/worldgen/**` (3) | the jar, verbatim (`#c:in_nether` is dropped at load: 26.3 has no `c:` tags) |
| `content/data/yungsapi/tags/worldgen/structure/*` (2) | the jar, verbatim, under the `yungsapi` namespace the manifest lists |
| `content/data/betterfortresses/worldgen/structure/fortress.json` | the jar **plus** the two hand patches in `tools/apply_patches.py` (terrain kernel key, `size` capped to the pin's bound) |
| `content/data/betterfortresses/worldgen/structure_set/fortress.json` | the jar **plus** the placement patch (`yungsapi:enhanced_random_spread` → `minecraft:random_spread` + `horizon:exclusion_zone`) |
| `content/data/betterfortresses/worldgen/template_pool/*` | the jar **minus** the two `yungsapi:mod_loaded` (Create) elements whose condition the pin cannot run, and their two templates |
| `betterfortresses.hmod` | built from `content/` at the campaign pin by `cargo-horizon-mod`, with `LICENSE`, `COPYING` and this file appended inside the archive by `tools/notice.py` |

No Java was translated. The jar's 26 classes (five structure processors, the
config module, three mixins) are **not** carried: the processors are Java
processors the pin has no data form for, and the mixins patch vanilla code. What
the port does instead is recorded in `notes.md` under "Gaps".
