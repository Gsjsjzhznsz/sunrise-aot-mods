# Credits and asset licence audit

## Upstream project

- Repository: <https://github.com/GTNewHorizons/ironchest>
- Audited branch/commit: `master` at
  `cee0e1216199f53a681c6baa702c8bdec64307f9` (2026-11-21).
- `LICENSE.txt`: GNU General Public License, version 3. GitHub reports SPDX
  `GPL-3.0` (the text does not contain an "or later" grant).
- Copyright notice in `LICENSE.txt`: `Copyright (c) 2016-2021 - Alkalus`.
- Authorship credited by the project: cpw, ProgWML6, GTNewHorizons contributors;
  `README.md` says "a GPL v3 licensed mod by cpw"; `mcmod.info` credits
  "cpw, based on an original idea by Lishid".

## Asset provenance findings

The repository has no per-file licence headers, no asset manifest, and no
documented contributor chain for the PNG/XCF files under
`src/main/resources/assets/ironchest/textures/` (including
`texturesheet.xcf` and `itemsheet.xcf`). The only licence statement is the
repository-level GPL-3.0 text. This is not enough to prove that every texture
was authored by a GPL-3.0 licensor, and a GPL-3.0-only grant cannot safely be
relicensed as GPL-3.0-or-later without an explicit "or later" permission.

**Decision: Option A.** No PNG, XCF, model or texture from the upstream Java
project is copied, read or redistributed by this repository. Only names,
gameplay facts and the general idea of tiered chests are used, as permitted by
the GPL-3.0 terms when they apply. All textures and models here are original
procedural output of `tools/gen_assets.py`.

No Mojang/Minecraft PNG is copied either. Vanilla content is referenced only by
registry ID in recipes and models (for example `minecraft:chest`,
`minecraft:copper_ingot`, `minecraft:glass`), which does not redistribute
Mojang assets.

## This repository's assets

- Generator: `tools/gen_assets.py` (deterministic, no external modules).
- Output: `assets/ironchest/textures/**`, `assets/ironchest/models/**`,
  `assets/ironchest/blockstates/**`, `data/ironchest/**`, `icon.png` and the
  registry page preview `page/overview.png`. The preview is a render of the
  same procedural textures, not a screenshot of the game or of another mod.
- Licence for these generated assets and the Rust code:
  **GPL-3.0-or-later**, matching `LICENSE` and the manifest.

If upstream textures are ever considered for reuse, the contributor must first
obtain a written, asset-specific GPL-3.0-or-later grant and add it here, then
change `tools/gen_assets.py` so it does not overwrite those files.
