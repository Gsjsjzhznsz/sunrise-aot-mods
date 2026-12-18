"""Writes AE2's assets/ and data/ for the fork build (ae2-fork/), from the upstream content mod.

The upstream content (`../ae2-content`, written by `../ae2-horizon/tools/make_content_mod.py` from the Fabric jar;
the facades need a Horizon cache, so it is read, not regenerated here) is reused as it is, with what the fork reads
differently:

- no `horizon-mod.toml` inside: the fork mod's own manifest is the only one;
- the W guide's pages move from `data/ae2/ae2guide/` to `assets/ae2/ae2guide/` (GuideME reads assets on the client);
- shape tables name their properties as a list (`"properties": ["facing"]`, the fork refuses `"property"`);
- the storage cells' status light reads the item tint source `ae2:cell_status` (the fork's `item_tint_source`, from
  the cell's own data) instead of `minecraft:custom_model_data` written on the stack;
- the content's `data/ae2/horizon/` (block, item, menu declarations) is Sunrise's `data/ae2/sunrise/`;
- the cables' models and blockstates are AE2's own cable baking (`make_cables.py`), and each cable block has `x_core`;
- `src/blocks_gen.rs`: every block whose template brings a vanilla block entity (beacon, barrel, shulker box, skull),
  so the mod declares its own block entity type for each and the vanilla one never appears (no beacon beam, no
  skull renderer).

Usage: python make_fork_content.py [content folder]   (writes ../assets, ../data and ../src/blocks_gen.rs)
"""

import json
import os
import shutil
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import make_cables  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
SOURCE = os.path.join(ROOT, "..", "ae2-content")
ID = "ae2"
# Templates whose vanilla block carries a block entity of its own.
BE_TEMPLATES = ("minecraft:beacon", "minecraft:barrel", "minecraft:shulker_box", "minecraft:skeleton_skull")


# This port's own GUI lines, with no AE2 key (en_us only; other languages fall back to it).
PORT_LANG = {
    "gui.ae2.sunrise.CondenserNeedsComponent": "Needs a bigger storage component",
    "gui.ae2.sunrise.CpuInfo": "%1$s: %2$s bytes, %3$s co-processors",
    "gui.ae2.sunrise.NotFormed": "Not formed",
    "gui.ae2.sunrise.StallMachines": "Waiting for machines",
    "gui.ae2.sunrise.StallNoPower": "No power",
    "gui.ae2.sunrise.Stalled": "Stalled",
}

def fix_shapes(table):
    if isinstance(table, dict) and "property" in table:
        table = dict(table)
        table["properties"] = [table.pop("property")]
    return table


def CELL_ITEM(name):
    return name.startswith(("item_storage_cell_", "fluid_storage_cell_", "portable_item_cell_", "portable_fluid_cell_"))


def cell_tint(data, cell):
    """An item's tints as 26.3 reads them. A cell's light (tint 1) from the `ae2:cell_status` tint source
    (StorageCellItem's and AbstractPortableCell's colour handlers: CellState.getStateColor). A `minecraft:dye` default
    (a portable cell's housing, AbstractPortableCell.getColor; the memory card's pins, MemoryCardItem.getColor) is ARGB
    in 26.3: the content's plain RGB default has alpha 0, which leaves that layer unseen, so it is made opaque."""
    model = json.loads(data)
    for tint in model.get("model", {}).get("tints", []):
        if cell and tint.get("type") == "minecraft:custom_model_data":
            tint.clear()
            tint.update({"type": "ae2:cell_status", "default": 65280})
        elif tint.get("type") == "minecraft:dye" and 0 <= tint.get("default", -1) <= 0xFFFFFF:
            tint["default"] = (0xFF000000 | tint["default"]) - (1 << 32)
    return (json.dumps(model, indent=2) + "\n").encode()


# Guide pictures of things a page already shows as a 3D scene: dropped (the scene stays). AE2's diagrams (pattern
# screens, flow charts, the P2P portal drawing, the key icons) are its authors' art and stay.
PICTURE_SWAP = {
    "![A formed Quantum Network Bridge](../assets/diagrams/quantum_bridge_demonstration.png)\n": "",
    "![Meteorite Crater](../assets/assemblies/meteorite-crater.png)": "",
}


def sunrise_path(rel):
    """The content's (and the overrides') `data/<ns>/horizon/` declarations are Sunrise's `data/<ns>/sunrise/`."""
    parts = rel.split("/")
    if len(parts) > 2 and parts[0] == "data" and parts[2] == "horizon":
        parts[2] = "sunrise"
    return "/".join(parts)


# fixG: the parts whose own block's model lies on its back (bus.rs `model_near` > 0: displays, level emitters, the
# cable interface, pattern provider and energy acceptor, the cable anchor). Placed against a block they now face it,
# as AE2's PartPlacement puts a part on the side toward the clicked block (`facing` names that side, as a cell's part
# side does: a pattern provider pushes into it, the back joins a cable): `x_front` true. Their model then sits against
# that block, screen to the player: the back-lying model turned as for the opposite facing. `x_front` false (every
# block placed before, the cable bus's own draw, a part placed on a cable) keeps the old meaning: `facing` the screen's
# way, the back on the block behind it.
FRONT_MOUNTED = (
    "terminal", "crafting_terminal", "pattern_encoding_terminal", "pattern_access_terminal", "storage_monitor",
    "conversion_monitor", "monitor", "semi_dark_monitor", "dark_monitor", "hz_monitor_lit", "hz_semi_dark_monitor_lit",
    "hz_dark_monitor_lit", "level_emitter", "energy_level_emitter", "cable_interface", "cable_pattern_provider",
    "cable_energy_acceptor", "cable_anchor",
)
OPPOSITE = {"down": "up", "up": "down", "north": "south", "south": "north", "west": "east", "east": "west"}


def front_mounted_blockstate(data):
    """fixG: every case gets `x_front` false; each facing gets an `x_front` true copy of its opposite's models."""
    bs = json.loads(data)
    if "multipart" in bs:
        old = bs["multipart"]
        new = []
        for front in (False, True):
            for case in old:
                when = case.get("when", {})
                if "facing" not in when:
                    if not front:
                        new.append(case)
                    continue
                c = json.loads(json.dumps(case))
                if front:
                    c["when"]["facing"] = OPPOSITE[when["facing"]]
                c["when"]["x_front"] = "true" if front else "false"
                new.append(c)
        bs["multipart"] = new
    else:
        variants = {}
        for front in (False, True):
            for key, v in bs["variants"].items():
                props = dict(p.split("=", 1) for p in key.split(",") if p)
                if front:
                    props["facing"] = OPPOSITE[props["facing"]]
                props["x_front"] = "true" if front else "false"
                variants[",".join(f"{k}={props[k]}" for k in sorted(props))] = v
        bs["variants"] = variants
    return dump_json(bs)


def front_mounted_decl(data):
    """fixG: `x_front` declared (false by default), and the shapes by facing and `x_front` (true: the opposite's)."""
    decl = json.loads(data)
    decl.setdefault("state_properties", {})["x_front"] = {"type": "boolean"}
    decl.setdefault("default_state", {})["x_front"] = "false"
    for key in ("shapes", "collision_shapes", "interaction_shapes"):
        table = decl.get(key)
        if not isinstance(table, dict) or table.get("properties") != ["facing"]:
            continue
        values = {}
        for f, boxes in table["values"].items():
            values[f"{f},false"] = boxes
            values[f"{OPPOSITE[f]},true"] = boxes
        table["properties"] = ["facing", "x_front"]
        table["values"] = values
    return json.dumps(decl, indent=2).encode()


def dump_json(obj):
    return (json.dumps(obj, indent=2) + "\n").encode()


# Java's EnergyCellBlock (glassProps: MapColor.NONE, glass sounds; `fullness` 0..4), CreativeEnergyCellBlock (glassProps,
# no state) and EnergyAcceptorBlock (metalProps, no state) have no container and no orientation: a plain full block
# template, not the barrel's `facing`/`open` and its menu. AE2's block entity type is still theirs (BE_BLOCKS).
ENERGY_BLOCKS = {
    "energy_cell": ("minecraft:glass", True),
    "dense_energy_cell": ("minecraft:glass", True),
    "creative_energy_cell": ("minecraft:glass", False),
    "energy_acceptor": ("minecraft:iron_block", False),
}
ENERGY_TEMPLATE = "minecraft:iron_block"


# Crafting CPU blocks: moved off minecraft:barrel (unused facing/open) onto minecraft:beacon; monitor keeps facing.
CRAFTING_BLOCKS = (
    "crafting_unit", "crafting_accelerator", "crafting_monitor",
    "1k_crafting_storage", "4k_crafting_storage", "16k_crafting_storage", "64k_crafting_storage", "256k_crafting_storage",
)
FACING_VALUES = ["north", "south", "west", "east", "up", "down"]


def apply_block_state_cuts(name, decl):
    """Steps 1-2 of BLOCK-STATES.md: legacy hz_* twins and crafting blocks onto single-state beacon template."""
    if name.startswith(("hz_fcb", "hz_fcl")):
        decl["template"] = "minecraft:beacon"
        decl.setdefault("properties", {}).setdefault("light", 0)
    elif name.startswith("hz_fcable_"):
        decl["template"] = "minecraft:beacon"
        decl.setdefault("properties", {}).setdefault("light", 0)
        decl.pop("state_properties", None)
        decl.pop("default_state", None)
    elif name in CRAFTING_BLOCKS and decl.get("template") == "minecraft:barrel":
        decl["template"] = "minecraft:beacon"
        decl.setdefault("properties", {})["light"] = 0
        if isinstance(decl.get("components"), dict):
            decl["components"].pop("!minecraft:cooking_fuel", None)
            if not decl["components"]:
                decl.pop("components", None)
        if name == "crafting_monitor":
            decl.setdefault("state_properties", {})["facing"] = {"type": "enum", "values": list(FACING_VALUES)}
            decl.setdefault("default_state", {})["facing"] = "north"


def energy_block(name, decl):
    """`name`'s declaration and blockstate as Java's (the content's are barrel-templated, with `stage`)."""
    sounds, fullness = ENERGY_BLOCKS[name]
    decl = {
        "template": ENERGY_TEMPLATE,
        "properties": {"hardness": 2.2, "sounds": sounds, "explosion_resistance": 11.0, "requires_tool": False},
    }
    if sounds == "minecraft:glass":
        decl["properties"]["map_color"] = 0
    if fullness:
        decl["state_properties"] = {"fullness": {"type": "enum", "values": [str(i) for i in range(5)]}}
        decl["default_state"] = {"fullness": "0"}
        variants = {f"fullness={i}": {"model": f"{ID}:block/{name}_{i}"} for i in range(5)}
    else:
        variants = {"": {"model": f"{ID}:block/{name}"}}
    return decl, dump_json({"variants": variants})


# AE2's unsupported developer tools (appeng.debug; AEBlocks / AEItems "DEBUG"): always registered; the creative tab
# (and so JEI) lists them only with `unsupportedDeveloperTools` on (src/dev_tools.rs adds them to the tab). Blocks:
# metalProps on AE2's own block entity (a barrel template, as the energy acceptor); items: a plain item.
DEBUG_BLOCKS = ("debug_item_gen", "debug_chunk_loader", "debug_phantom_node", "debug_cube_gen", "debug_energy_gen")
DEBUG_ITEMS = ("debug_eraser", "debug_meteorite_placer", "debug_card", "debug_replicator_card")


def debug_tools(out):
    """The developer tools' declarations, blockstates, item definitions and loot (AE2's generated files, in 26.3's
    forms; the content already has their models and AE2's lang)."""
    def item_def(model):
        return dump_json({"model": {"type": "minecraft:model", "model": model}})
    for name in DEBUG_BLOCKS:
        out[f"data/{ID}/sunrise/block/{name}.json"] = json.dumps({
            "template": "minecraft:barrel",
            "properties": {"hardness": 2.2, "sounds": "minecraft:iron_block", "explosion_resistance": 11.0},
            "components": {"!minecraft:cooking_fuel": {}},
        }, indent=2).encode()
        out[f"assets/{ID}/blockstates/{name}.json"] = dump_json({"variants": {"": {"model": f"{ID}:block/{name}"}}})
        out[f"assets/{ID}/items/{name}.json"] = item_def(f"{ID}:block/{name}")
        out[f"data/{ID}/loot_table/blocks/{name}.json"] = dump_json({"type": "minecraft:block", "pools": [{
            "bonus_rolls": 0, "entries": [{"type": "minecraft:item", "name": f"{ID}:{name}"}], "rolls": 1,
            "condition": {"type": "minecraft:survives_explosion"}}]})
    for name in DEBUG_ITEMS:
        out[f"data/{ID}/sunrise/item/{name}.json"] = json.dumps({"template": "minecraft:paper"}, indent=2).encode()
        out[f"assets/{ID}/items/{name}.json"] = item_def(f"{ID}:item/{name}")
    # Mined with a pickaxe, as AE2's `mineable/pickaxe` tag lists them.
    tag = "data/minecraft/tags/block/mineable/pickaxe.json"
    if tag in out:
        t = json.loads(out[tag])
        t["values"] += [f"{ID}:{n}" for n in DEBUG_BLOCKS if f"{ID}:{n}" not in t["values"]]
        out[tag] = dump_json(t)
    return [(n, "minecraft:barrel") for n in DEBUG_BLOCKS]


def main(source):
    files = {}
    for tree in ("assets", "data"):
        base = os.path.join(source, tree)
        for dirpath, _, names in os.walk(base):
            for n in names:
                full = os.path.join(dirpath, n)
                rel = sunrise_path(os.path.relpath(full, source).replace(os.sep, "/"))
                with open(full, "rb") as f:
                    files[rel] = f.read()
    out = {}
    be_blocks = []
    energy_states = {}
    for rel, data in files.items():
        if rel.startswith(f"data/{ID}/ae2guide/"):
            rel = rel.replace(f"data/{ID}/ae2guide/", f"assets/{ID}/ae2guide/", 1)
            if rel.endswith(".md"):
                for pic, swap in PICTURE_SWAP.items():
                    data = data.replace(pic.encode(), swap.encode())
        if rel.startswith(f"data/{ID}/sunrise/block/") and rel.endswith(".json"):
            decl = json.loads(data)
            for key in ("shapes", "collision_shapes"):
                if key in decl:
                    decl[key] = fix_shapes(decl[key])
            # The light tunnel's output lights by its state (LightP2PTunnelPart): `light` 0..15 and `state_light`.
            if rel.endswith("/light_p2p_tunnel.json"):
                decl.setdefault("state_properties", {})["light"] = {"type": "enum", "values": [str(i) for i in range(16)]}
                decl.setdefault("default_state", {})["light"] = "0"
                decl["state_light"] = {"properties": ["light"], "values": {str(i): i for i in range(16)}, "default": 0}
            # The spatial anchor shows whether it is powered (spatial.rs sets it): its `_on` model.
            if rel.endswith("/spatial_anchor.json"):
                decl.setdefault("state_properties", {})["powered"] = {"type": "boolean"}
            # The annihilation plane takes enchantments in a table and an anvil (its item's `minecraft:enchantable`; the
            # `minecraft:enchantable/*` tags list it): AnnihilationPlaneItem.isEnchantable.
            if rel.endswith("/annihilation_plane.json"):
                decl.setdefault("components", {})["minecraft:enchantable"] = {"value": 10}
            # fixE: the light detector lets the sky's light through (LightDetectorBlock: no occlusion, skylight passes
            # down), so its own block has the sky's full 15 and noon sun gives AE2's 9. Sunrise takes a shulker box
            # template's dry skylight answer (none down: 14 here); a beacon's follows the declared outline, a partial
            # one passing it. The beacon's light 15 is cleared; `facing` (shulker's own) is declared, placed on the
            # clicked face by misc_blocks::placement.
            if rel.endswith("/light_detector.json") and decl.get("template") == "minecraft:shulker_box":
                decl["template"] = "minecraft:beacon"
                decl.setdefault("properties", {}).update({"light": 0, "sounds": "minecraft:shulker_box", "explosion_resistance": 2.0})
                decl.setdefault("state_properties", {})["facing"] = {"type": "enum", "values": ["down", "up", "north", "south", "west", "east"]}
                decl.setdefault("default_state", {})["facing"] = "up"
            name = os.path.basename(rel)[:-5]
            # W1: the cable bus's shape and light twins of worlds saved before the single `ae2:cable_bus` are only
            # converted (bus.rs `migrate`): no shapes of their own (they stand for a tick at most), no item.
            if name.startswith(("hz_fcb", "hz_fcl")):
                decl.pop("shapes", None)
            apply_block_state_cuts(name, decl)
            # W2: paint's light is its state, as PaintSplotchesBlock.LIGHT_LEVEL (0, 12 for one lumen splotch, 15 for
            # two or more), not the `hz_paint_lit*` twins (converted by bus.rs `migrate`).
            if name == "paint":
                decl.setdefault("state_properties", {})["light_level"] = {"type": "enum", "values": ["0", "1", "2"]}
                decl.setdefault("default_state", {})["light_level"] = "0"
                decl["state_light"] = {"properties": ["light_level"], "values": {"0": 0, "1": 12, "2": 15}, "default": 0}
            # W2: an illuminated panel's own block lights while powered (AbstractPanelPart: 15), not by a lit twin.
            if name in ("monitor", "semi_dark_monitor", "dark_monitor"):
                decl["state_light"] = {"properties": ["powered"], "values": {"false": 0, "true": 15}, "default": 0}
            if make_cables.is_cable_block(os.path.basename(rel)[:-5]):
                make_cables.add_core_state(decl)
                # W1: a cable is an item, as Java's ColoredPartItem (no block): it places `ae2:cable_bus` (bus.rs
                # `place_cable`). The old block stays, item-less and hidden, for worlds saved before (bus.rs migration).
                decl["item"] = False
                out[f"data/{ID}/sunrise/item/{os.path.basename(rel)}"] = dump_json({"template": "minecraft:paper"})
            if name in ENERGY_BLOCKS:
                decl, energy_states[name] = energy_block(name, decl)
                be_blocks.append((name, decl["template"]))
            elif decl.get("template") in BE_TEMPLATES:
                be_blocks.append((os.path.basename(rel)[:-5], decl["template"]))
            data = json.dumps(decl, indent=2).encode()
        if rel.startswith(f"assets/{ID}/items/") and (CELL_ITEM(os.path.basename(rel)) or b"minecraft:dye" in data):
            data = cell_tint(data, CELL_ITEM(os.path.basename(rel)))
        out[rel] = data
    for name, states in energy_states.items():
        out[f"assets/{ID}/blockstates/{name}.json"] = states
    lang = f"assets/{ID}/lang/en_us.json"
    if lang in out:
        table = json.loads(out[lang].decode("utf-8", "replace"))
        # This port's own screen lines (craft_screens.rs, condenser.rs), in English only.
        table.update(PORT_LANG)
        out[lang] = json.dumps(table, indent=2, ensure_ascii=False).encode()
    # The cables as AE2 bakes them (the content's `hz_cable` models had a core in every straight run and end caps).
    make_cables.write(out)
    # Files this port wrote by hand (the spatial anchor's powered look, its menus' slot counts): tools/overrides/.
    over = os.path.join(HERE, "overrides")
    for dirpath, _, names in os.walk(over):
        for n in names:
            full = os.path.join(dirpath, n)
            out[sunrise_path(os.path.relpath(full, over).replace(os.sep, "/"))] = open(full, "rb").read()
    # The developer tools (their textures are in tools/overrides/).
    be_blocks += debug_tools(out)
    # W1: Java's single `ae2:cable_bus` (tools/overrides/.../block/cable_bus.json) is mined with a pickaxe, as Java's
    # mineable/pickaxe lists it.
    pick = f"data/minecraft/tags/block/mineable/pickaxe.json"
    if pick in out:
        tag = json.loads(out[pick])
        if f"{ID}:cable_bus" not in tag["values"]:
            tag["values"] = sorted(tag["values"] + [f"{ID}:cable_bus"])
        out[pick] = dump_json(tag)
    # fixG: the back-lying parts' front-mounted states.
    for name in FRONT_MOUNTED:
        bs, decl = f"assets/{ID}/blockstates/{name}.json", f"data/{ID}/sunrise/block/{name}.json"
        if bs in out and decl in out:
            out[bs] = front_mounted_blockstate(out[bs])
            out[decl] = front_mounted_decl(out[decl])
        else:
            print("fixG: no blockstate or declaration for", name)
    # The meteorites: AE2's structure and structure set, the structure's type being this port's own (src/meteor.rs).
    out["data/ae2/worldgen/structure/meteorite.json"] = (json.dumps({"type": "ae2:meteorite", "biomes": "#ae2:has_meteorites", "spawn_overrides": {}, "step": "top_layer_modification"}, indent=2) + "\n").encode()
    out["data/ae2/worldgen/structure_set/meteorite.json"] = (json.dumps({"placement": {"type": "minecraft:random_spread", "salt": 124895654, "separation": 8, "spacing": 32}, "structures": [{"structure": "ae2:meteorite", "weight": 1}]}, indent=2) + "\n").encode()
    # The spatial storage dimension's biome (the level itself is registered in code: src/spatial.rs).
    # In 26.3's biome form (AE2's jar has the 1.21 one, which Sunrise ed3ac19 refuses): colours are attributes, carvers a list.
    out["data/ae2/worldgen/biome/spatial_storage.json"] = (json.dumps({
        "attributes": {
            "minecraft:gameplay/natural_mob_spawns": {"argument": {"spawn_costs": {}, "spawns_by_category": {k: [] for k in (
                "ambient", "axolotls", "creature", "misc", "monster", "underground_water_creature", "water_ambient", "water_creature")}},
                "modifier": "overlay"},
            "minecraft:visual/sky_color": "#111111", "minecraft:visual/fog_color": "#000000", "minecraft:visual/water_fog_color": "#050533"},
        "carvers": [], "downfall": 0.0, "effects": {"water_color": "#3f76e4"}, "features": [], "has_precipitation": False,
        "temperature": 0.5}, indent=2) + "\n").encode()
    for tree in ("assets", "data"):
        shutil.rmtree(os.path.join(ROOT, tree), ignore_errors=True)
    for rel, data in out.items():
        path = os.path.join(ROOT, *rel.split("/"))
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as f:
            f.write(data)
    be_blocks.sort()
    lines = [
        "// Written by tools/make_fork_content.py from the content's block declarations: don't edit.",
        "",
        "/// Every AE2 block with a block entity type of its own (a template with a vanilla block entity, or an energy",
        "/// block's plain one), and that template.",
        "pub(crate) const BE_BLOCKS: &[(&str, &str)] = &[",
    ]
    lines += [f"    ({json.dumps(n)}, {json.dumps(t)})," for n, t in be_blocks]
    lines.append("];")
    with open(os.path.join(ROOT, "src", "blocks_gen.rs"), "w", encoding="utf8", newline="\n") as f:
        f.write("\n".join(lines) + "\n")
    print(len(out), "files written under", ROOT, ";", len(be_blocks), "blocks with a block entity template")
    # JEI's categories and the Fluix Researcher's trades come from their own scripts, into the trees just rewritten.
    import subprocess
    for script in ("make_jei.py", "make_trades.py"):
        subprocess.run([sys.executable, os.path.join(HERE, script)], check=True)


def commands_menu():
    """The `/ae2` commands menu's pages (`../../tools/commands-menu/ae2.json`), written into assets/ after the wipe."""
    import importlib.util
    path = os.path.join(ROOT, "..", "tools", "commands-menu", "pages.py")
    spec = importlib.util.spec_from_file_location("commands_menu_pages", path)
    pages = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(pages)
    pages.install(ROOT, "ae2")


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else SOURCE)
    commands_menu()
