# Credits: art and sound assets

The images (`.png`), texture animation files (`.png.mcmeta`), sounds (`.ogg`) and `sounds.json`
in this folder come from **Draconic Evolution** by **brandon3055 and contributors**
(https://github.com/Draconic-Inc/Draconic-Evolution, branch `1.21`, downloaded 2026-11-26).

They are licensed under the **Creative Commons Attribution-NonCommercial-ShareAlike 4.0
International** licence (CC BY-NC-SA 4.0): https://creativecommons.org/licenses/by-nc-sa/4.0/

Sunny Evolution redistributes them under the same licence. Non-commercial use only; any
changed versions must also be shared under CC BY-NC-SA 4.0 with this credit kept.

## Changes

- 2026-11-26: copied unchanged. Folder layout kept as in the original (`textures/`, `models/`
  for the three model texture images, `sounds/`). The GUI texture sets under `textures/gui/light`
  and `textures/gui/dark` came from the original's generated asset folder.
- Not copied: two sponsor/server badge images (textures/special/), GIMP source files (`.xcf`), 3D model geometry (`.obj`/`.mtl`), shaders, model and
  blockstate JSON, language files, and all code and data (those are under the original's
  All Rights Reserved terms, not CC).
- Future changes (renames to `sunnyevolution` ids, recolours, edits) must be listed here.

Draconic Evolution's code is All Rights Reserved and is not included anywhere in Sunny Evolution.

## Changes made by Sunny Evolution

- Files renamed to Sunny Evolution ids as listed in `spec/asset-map.md`.
- `sounds.json`: the sound file references now use the `sunnyevolution` namespace (and the renamed `displacer_portal` file) and the unused `category` keys are removed; event names unchanged.
- Added our own generated textures (not from the original): `textures/block/generated/*_node.png`, `textures/item/generated/*eclipse*.png`.
- Copies of `textures/particle/energy_beam_*.png` and `white_orb.png` in `textures/block/fx/`, and `textures/block/fx/spark_strip.png`: the 8 `spark_*.png` frames side by side in one image.
- Copies of `textures/particle/reactor_beam.png` and `reactor_energy_beam.png` in `textures/block/fx/`.
- Our own generated pictures of the reactor parts: `textures/item/generated/reactor_*.png`.
- Our own animated portal surface: `textures/block/generated/displacer_portal_swirl.png`.
- Our own bottled soul picture: `textures/item/generated/bottled_soul.png`.
- Copies of `textures/entity/warden_crystal_beam.png`, `guardian_fireball.png`, `chaos_guardian.png`, `warden_crystal.png` and `textures/item/equipment/chaos_shader.png` in `textures/block/fx/`.
- Our own flow gate faces `textures/block/generated/*_flow_gate_{front,back,side}.png`, composed from the copied `energy_flow_gate.png` / `fluid_flow_gate.png` (their metal, arrow and indicator areas).
