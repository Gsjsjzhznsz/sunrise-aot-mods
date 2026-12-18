# 0.1.0-alpha.1 (Unreleased)

Not yet released: no tag exists. The manifests already read `0.1.0-alpha.1`, so `cargo sunrise-mod release
0.1.0-alpha.1` is the first release; pre-release versions follow SemVer (`0.1.0-alpha.2`, then `0.1.0-beta.1`).
Targets game 26.3 on Sunrise Dev `814d486a73389a36d02a4e5b1e04e43edd13a439`, the pin in `sunrise-mod.toml`.

First Sunrise scaffold of Mystical Agriculture, carried over from AdLf0208's Horizon 0.2.1 port (parity target:
Mystical Agriculture 9.0.12):

- The Inferium Crop block, Inferium Seeds, Inferium Essence, the Prosperity Ingot and the Inferium Ingot, with the
  original's textures, models and language entries.
- Two recipes: Inferium Seeds and the Inferium Ingot.
- The harvest rules as a unit-tested runtime (`src/runtime.rs`); not yet wired to the running game.
- `LICENSE` and `LICENSE-NOTICE.md` (MIT, BlakeBr0 and the Horizon port) travel in the package.
- Registry page (`page.toml`, `icon.png`) and the release workflow (`.github/workflows/sunrise-release.yml`).

Not in this release: the other crop tiers, the Infusion and Awakening Altars and the rest of the mod's machines.
