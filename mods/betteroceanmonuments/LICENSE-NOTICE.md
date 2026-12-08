# Licence notice — YUNG's Better Ocean Monuments, Horizon port

This package is a **port** (a clean-room carry of the mod's data, not a copy of
its code) of **YUNG's Better Ocean Monuments 4.1.2** for Minecraft Java 26.3 on
Horizon.

## Original work

- **Mod:** YUNG's Better Ocean Monuments (`betteroceanmonuments`)
- **Version ported:** `1.21.1-NeoForge-4.1.2`
- **File:** `YungsBetterOceanMonuments-1.21.1-NeoForge-4.1.2.jar`
  1,025,571 B, SHA-1 `fba629defdb92ad99ec4f411895afb6e19555a18`,
  SHA-256 `cdcf8fe0e08c75261048d43c6ed4898972d23e096dd04a2524c136f06416ab02`
- **Authors (from the jar's `META-INF/neoforge.mods.toml`):** YUNGNICKYOUNG, Tera
- **Upstream:** <https://github.com/YUNG-GANG/YUNGs-Better-Ocean-Monuments>
  (analysis only; processors were read for behaviour, no Java was copied)
- **Licence:** **GNU Lesser General Public License v3.0** — the jar's
  `META-INF/neoforge.mods.toml` declares `license = "LGPLv3"`, and the jar ships
  the LGPL-3.0 text as `LICENSE_YungsBetterOceanMonuments`. That text is this
  port's `LICENSE`, copied byte-for-byte from the jar.

## What this port is

The mod is worldgen data plus ten Java structure processors. This port carries
the data (`data/betteroceanmonuments/**`, the 59 structure templates,
`assets/betteroceanmonuments/lang/**`) and expresses the processors as the
game's own data-driven processor types (`horizon:flood_air`, `horizon:waterlog`,
`horizon:keep_world_block`, `horizon:pick`, `horizon:yung_pillar`,
`minecraft:rule`). No Java code, bytecode or decompiled source was copied or
translated; the processor behaviour was read from the public repository and
re-expressed as data.

## Copyleft obligations

The port is distributed under the **same licence, LGPL-3.0**, and its complete
corresponding source travels with it (the port directory: `content/`,
`patches/`, `tools/`, `notes.md`, `FINDINGS.md`). The port is **local-only**
until the campaign maintainer approves publication (ARCHITECTURE.md §8).

## Files read from the jar, and where the data came from

| File | Use |
|---|---|
| `META-INF/neoforge.mods.toml` | licence, author, version, dependency (`yungsapi`) |
| `LICENSE_YungsBetterOceanMonuments` | the licence text shipped as `LICENSE` here |
| `data/betteroceanmonuments/**` | carried into `content/data/betteroceanmonuments/**` |
| `assets/betteroceanmonuments/lang/*.json` | carried into `content/assets/betteroceanmonuments/lang/` |
| `com/yungnickyoung/.../world/processor/*.class` | **not copied**; the repository sources of the same processors were read for behaviour |
