"""Writes Elevator's assets/ and data/ for the fork build (elevator-fork/), from the Fabric jar.

It reuses make_content.py (the Horizon port's content tool, kept here with guide_index.py) and changes what Sunrise
reads differently:

- the block declaration: a white wool template (a mod block entity type is declared in code, so no beacon is
  needed), `properties.occludes: false` for Block.Properties.noOcclusion(), and a `state_light` table so each `light`
  value gives off that much light (upstream needed a mixin on the state table for this), and
  `shapes_from_block_entity`, so a camouflage's outline and collision are the elevator's (`BlockEntityRef::set_shapes`);
- no `horizon-mod.toml` inside: the fork mod's own manifest is the only one.

The guide's translations (`ae2guide/_<lang>/`) are written by hand and kept.

Usage: python make_fork_content.py [jar]   (writes ../assets and ../data next to this folder)
"""

import io
import json
import os
import shutil
import sys
import tempfile
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
UPSTREAM_TOOLS = HERE
sys.path.insert(0, UPSTREAM_TOOLS)
import make_content  # noqa: E402

# The Fabric jar of Elevator 1.16.6 for 26.3: the first argument, or ELEVATOR_JAR.
JAR = os.environ.get("ELEVATOR_JAR", "elevatorid-fabric-26.3-1.16.6.jar")
GUIDE = os.path.join(ROOT, "assets", "elevatorid", "ae2guide")
# Hand-written: kept across a run.
KEEP = ["_de_de", "_es_es"]


# Each dye colour's map colour id (`DyeColor.getMapColor`), as the Java block's `mapColor(dye)`.
MAP_COLOURS = {c: n for c, n in zip("white orange magenta light_blue yellow lime pink gray light_gray cyan purple blue brown green red black".split(), [8, *range(15, 30)])}


def block_declaration(colour):
    decl = make_content.block_declaration()
    decl["template"] = "minecraft:white_wool"
    decl["properties"]["occludes"] = False
    decl["properties"]["map_color"] = MAP_COLOURS[colour]
    decl["state_light"] = {"properties": ["light"], "values": {str(n): n for n in range(16)}, "default": 0}
    decl["shapes_from_block_entity"] = True
    return decl


def main(jar):
    with tempfile.TemporaryDirectory() as tmp:
        out = os.path.join(tmp, "content.hmod")
        make_content.main(jar, out)
        files = {}
        with zipfile.ZipFile(out) as z:
            for name in z.namelist():
                files[name] = z.read(name)
    files.pop("horizon-mod.toml", None)
    # Sunrise's loot pools take one `condition` object (`{"type": ..}`), as the other ports' tables have it. A 26.3 pool
    # has no `name` (the jar's old Forge-style key): dropped, and the table gets vanilla's `random_sequence`.
    prefix = f"data/{make_content.ID}/loot_table/"
    for name in [n for n in files if n.startswith(prefix)]:
        table = json.loads(files[name])
        table.setdefault("random_sequence", f"{make_content.ID}:{name[len(prefix):-len('.json')]}")
        for pool in table.get("pools", []):
            pool.pop("name", None)
            conditions = pool.pop("conditions", None)
            if conditions and len(conditions) == 1:
                pool["condition"] = conditions[0]
            elif conditions:
                pool["conditions"] = conditions
        files[name] = json.dumps(table, indent=1).encode()
    for colour in make_content.COLOURS:
        files[f"data/{make_content.ID}/horizon/block/elevator_{colour}.json"] = json.dumps(block_declaration(colour), indent=2).encode()
    # The W guide is the shared GuideME mod's (../guide-fork), as every fork port's: its pages are client assets.
    for name in [n for n in files if n.startswith(f"data/{make_content.ID}/ae2guide/")]:
        files["assets/" + name[len("data/"):]] = files.pop(name)
    files[f"assets/{make_content.ID}/ae2guide/guide.json"] = json.dumps(
        {"title": "Elevator", "start": "elevator.md"}).encode()
    kept = tempfile.mkdtemp()
    for k in KEEP:
        src = os.path.join(GUIDE, k)
        if os.path.isdir(src):
            shutil.copytree(src, os.path.join(kept, k))
        elif os.path.isfile(src):
            os.makedirs(os.path.dirname(os.path.join(kept, k)), exist_ok=True)
            shutil.copy2(src, os.path.join(kept, k))
    for tree in ("assets", "data"):
        shutil.rmtree(os.path.join(ROOT, tree), ignore_errors=True)
    for name, data in files.items():
        # Sunrise reads a content mod's blocks, items, menus and tabs from data/<id>/sunrise/ (Horizon's was horizon/).
        name = name.replace(f"data/{make_content.ID}/horizon/", f"data/{make_content.ID}/sunrise/", 1)
        path = os.path.join(ROOT, *name.split("/"))
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as f:
            f.write(data)
    shutil.copytree(kept, GUIDE, dirs_exist_ok=True)
    shutil.rmtree(kept, ignore_errors=True)
    print(len(files), "files written under", ROOT)




def commands_menu():
    """The `/elevatorid` commands menu's pages (`commands-menu/elevatorid.json`), written into assets/ after the wipe."""
    import importlib.util
    path = os.path.join(HERE, "commands-menu", "pages.py")
    spec = importlib.util.spec_from_file_location("commands_menu_pages", path)
    pages = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(pages)
    pages.install(ROOT, "elevatorid")


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else JAR)
    commands_menu()
