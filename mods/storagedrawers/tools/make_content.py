#!/usr/bin/env python3
"""Generate all static content of the Storage Drawers Sunrise port (see CONTENT-SPEC.md).

Run from anywhere: `python tools/make_content.py`. It deletes and rewrites its own outputs:
  assets/storagedrawers/{textures,models,blockstates,items,lang,config}   (never ae2guide/ or icon.png)
  data/storagedrawers/**, data/minecraft/tags/block/mineable/{axe,pickaxe}.json
  tools/lang-map.txt, tools/recipe-notes.md
Stdlib only.
"""
import json
import os
import re
import shutil
import sys
from pathlib import Path

MOD = Path(__file__).resolve().parent.parent
# The original mod's assets: a checkout of github.com/GTNewHorizons/StorageDrawers, given as the first argument or
# STORAGEDRAWERS_SRC (default: ../deps/storagedrawers-src beside this folder).
SRC = Path(sys.argv[1] if len(sys.argv) > 1 else os.environ.get("STORAGEDRAWERS_SRC", str(Path(__file__).resolve().parents[2] / "deps" / "storagedrawers-src"))) / "src/main/resources/assets/storagedrawers"
NS = "storagedrawers"
A = MOD / "assets" / NS
D = MOD / "data" / NS

WOODS = ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak"]
WOOD_TEX = {"oak": "oak", "spruce": "spruce", "birch": "birch", "jungle": "jungle", "acacia": "acacia",
            "dark_oak": "big_oak"}
UPGRADES = ["iron", "gold", "obsidian", "diamond", "emerald", "ruby", "tanzanite"]
HFACINGS = ["north", "east", "south", "west"]
HY = {"north": 0, "east": 90, "south": 180, "west": 270}


# ---------------------------------------------------------------- io helpers
def num(v):
    if isinstance(v, float) and v == int(v):
        return int(v)
    return v


def clean(o):
    if isinstance(o, list):
        return [clean(x) for x in o]
    if isinstance(o, dict):
        return {k: clean(v) for k, v in o.items()}
    return num(o)


def wjson(path, obj):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(clean(obj), indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def reset_outputs():
    for name in ("textures", "models", "blockstates", "items", "lang", "config"):
        shutil.rmtree(A / name, ignore_errors=True)
    shutil.rmtree(D, ignore_errors=True)
    for t in ("axe", "pickaxe"):
        p = MOD / "data/minecraft/tags/block/mineable" / f"{t}.json"
        if p.exists():
            p.unlink()


# ---------------------------------------------------------------- textures
def copy_textures():
    base = SRC / "textures"
    mapping = {"blocks": "block", "items": "item", "gui": "gui"}
    n = 0
    for old, new in mapping.items():
        for f in sorted((base / old).rglob("*")):
            if not f.is_file():
                continue
            rel = f.relative_to(base / old)
            if f.suffix == ".mcmeta" and not f.with_suffix(".png").exists():
                # block_config.mcmeta is mod config (trim/indicator geometry), not a texture's animation
                dest = A / "config" / "block_config.json"
            else:
                dest = A / "textures" / new / rel
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(f, dest)
            n += 1
    # The framed drawers' trim placeholder: the raw side's art under its own sprite, so a per-stack sprite swap
    # (sunrise#5951) can tell the trim faces from the side faces.
    raw = A / "textures" / "block" / "drawers_raw_side.png"
    shutil.copyfile(raw, raw.with_name("drawers_raw_trim.png"))
    return n + 1


# ---------------------------------------------------------------- model helpers
def default_uv(face, f, t):
    x1, y1, z1 = f
    x2, y2, z2 = t
    return {"down": [x1, 16 - z2, x2, 16 - z1], "up": [x1, z1, x2, z2],
            "north": [16 - x2, 16 - y2, 16 - x1, 16 - y1], "south": [x1, 16 - y2, x2, 16 - y1],
            "west": [z1, 16 - y2, z2, 16 - y1], "east": [16 - z2, 16 - y2, 16 - z1, 16 - y1]}[face]


def element(frm, to, faces):
    out = {}
    for face, v in faces.items():
        if isinstance(v, tuple):
            out[face] = {"uv": v[1], "texture": v[0]}
        else:
            out[face] = {"texture": v}
    return {"from": list(frm), "to": list(to), "faces": out}


def model(path, obj):
    wjson(A / "models" / f"{path}.json", obj)


def tex(name):
    return f"{NS}:block/{name}"


# Drawer geometry ------------------------------------------------------------
def drawer_elements(half):
    z0 = 8 if half else 0
    z1 = z0 + 1
    return [
        element([0, 0, z0], [16, 16, 16], {"down": "#ud", "up": "#ud", "south": "#s", "west": "#we", "east": "#we"}),
        element([1, 1, z1], [15, 15, z1], {"north": ("#front", [1, 1, 15, 15])}),
        element([0, 15, z0], [16, 16, z1], {"north": "#front", "down": "#trim"}),
        element([0, 0, z0], [16, 1, z1], {"north": "#front", "up": "#trim"}),
        element([0, 1, z0], [1, 15, z1], {"north": "#front", "east": "#trim"}),
        element([15, 1, z0], [16, 15, z1], {"north": "#front", "west": "#trim"}),
    ]


def overlay_elements(half):
    z0 = 8 if half else 0
    z1 = z0 + 1
    e = 0.01
    els = []
    body_f, body_t = [0, 0, z0], [16, 16, 16]
    faces = {}
    for face, var in (("down", "#ov_ud"), ("up", "#ov_ud"), ("south", "#ov_s"), ("west", "#ov_we"),
                      ("east", "#ov_we")):
        faces[face] = (var, default_uv(face, body_f, body_t))
    els.append(element([-e, -e, z0 - e], [16 + e, 16 + e, 16 + e], faces))
    # bars: only the face that points into the hole, pushed 0.01 toward the hole
    bars = [
        ("down", [0, 15, z0], [16, 16, z1], [0, 15 - e, z0], [16, 16, z1]),
        ("up", [0, 0, z0], [16, 1, z1], [0, 0, z0], [16, 1 + e, z1]),
        ("east", [0, 1, z0], [1, 15, z1], [0, 1, z0], [1 + e, 15, z1]),
        ("west", [15, 1, z0], [16, 15, z1], [15 - e, 1, z0], [16, 15, z1]),
    ]
    for face, of, ot, f, t in bars:
        els.append(element(f, t, {face: ("#ov_trim", default_uv(face, of, ot))}))
    return els


def write_templates():
    for half in (False, True):
        sfx = "half" if half else "full"
        model(f"block/drawer_template_{sfx}", {
            "parent": "minecraft:block/block",
            "textures": {"particle": "#s"},
            "elements": drawer_elements(half)})
        model(f"block/drawer_overlay_template_{sfx}", {
            "parent": "minecraft:block/block",
            "render_type": "minecraft:cutout",
            "textures": {"particle": "#ov_s"},
            "elements": overlay_elements(half)})
    for lvl in UPGRADES:
        for half in (False, True):
            sfx = "half" if half else "full"
            t = {"ov_s": tex(f"overlay_{lvl}"), "ov_trim": tex(f"overlay_{lvl}_trim")}
            if half:
                t.update(ov_ud=tex(f"overlay_{lvl}_h"), ov_we=tex(f"overlay_{lvl}_v"))
            else:
                t.update(ov_ud=tex(f"overlay_{lvl}"), ov_we=tex(f"overlay_{lvl}"))
            model(f"block/drawer_overlay_{lvl}_{sfx}",
                  {"parent": f"{NS}:block/drawer_overlay_template_{sfx}", "textures": t})


def drawer_model(path, half, front, trim, ud, we, s, render_type=None):
    obj = {"parent": f"{NS}:block/drawer_template_{'half' if half else 'full'}",
           "textures": {"front": tex(front), "trim": tex(trim), "ud": tex(ud), "we": tex(we), "s": tex(s)}}
    if render_type:
        obj["render_type"] = render_type
    model(path, obj)


COMP_INDS = ["off", "0", "1", "2", "3", "4", "5", "6"]


def comp_front_tex(front, ind):
    if ind == "off":
        return f"drawers_comp_front_{front}"
    if ind == "0":
        return f"drawers_comp_front_{front}_ind"
    return f"drawers_comp_front_{front}_ind{ind}"


def write_block_models():
    for w in WOODS:
        t = WOOD_TEX[w]
        for n in (1, 2, 4):
            drawer_model(f"block/{w}_full_drawers_{n}", False, f"drawers_{t}_front_{n}", f"drawers_{t}_trim",
                         f"drawers_{t}_side", f"drawers_{t}_side", f"drawers_{t}_side")
        for n in (2, 4):
            drawer_model(f"block/{w}_half_drawers_{n}", True, f"drawers_{t}_front_{n}", f"drawers_{t}_trim",
                         f"drawers_{t}_side_h", f"drawers_{t}_side_v", f"drawers_{t}_side")
        model(f"block/{w}_trim", {"parent": "minecraft:block/cube_all",
                                  "textures": {"all": tex(f"drawers_{t}_side")}})
    for n in (1, 2, 4):
        drawer_model(f"block/framed_full_drawers_{n}", False, f"drawers_raw_front_{n}", "drawers_raw_trim",
                     "drawers_raw_side", "drawers_raw_side", "drawers_raw_side", "minecraft:cutout")
    for n in (2, 4):
        drawer_model(f"block/framed_half_drawers_{n}", True, f"drawers_raw_front_{n}", "drawers_raw_trim",
                     "drawers_raw_side", "drawers_raw_side", "drawers_raw_side", "minecraft:cutout")
    model("block/framed_trim", {"parent": "minecraft:block/cube_all", "render_type": "minecraft:cutout",
                                "textures": {"all": tex("drawers_raw_side")}})
    for f in range(3):
        for ind in COMP_INDS:
            drawer_model(f"block/compacting_drawers_3_f{f}_{ind}", False, comp_front_tex(f, ind), "drawers_comp_trim",
                         "drawers_comp_side", "drawers_comp_side_2", "drawers_comp_side_2")
    model("block/controller", {"parent": "minecraft:block/cube", "textures": {
        "particle": tex("drawers_comp_side_2"), "down": tex("drawers_comp_side"), "up": tex("drawers_comp_side"),
        "north": tex("drawers_controller_front"), "south": tex("drawers_comp_side_2"),
        "east": tex("drawers_comp_side_2"), "west": tex("drawers_comp_side_2")}})
    model("block/controller_slave", {"parent": "minecraft:block/cube", "textures": {
        "particle": tex("drawers_comp_side_2"), "down": tex("drawers_comp_side"), "up": tex("drawers_comp_side"),
        "north": tex("drawers_comp_side_2"), "south": tex("drawers_comp_side_2"),
        "east": tex("drawers_comp_side_2"), "west": tex("drawers_comp_side_2")}})
    write_framing_table()


# Framing table (CommonFramingRenderer; left = trim closed at x=0, right = closed at x=16) ----------------
def table_elements(left, dx=0):
    base = "#base"
    trim = "#trim"
    els = []

    def add(f, t, faces):
        els.append(element([f[0] + dx, f[1], f[2]], [t[0] + dx, t[1], t[2]], faces))

    if left:
        base_y = [(1, 14, 1, 16, 16, 15)]
        trim_y = [(0, 14, 1, 1, 16, 15), (0, 14, 0, 1, 16, 1), (0, 14, 15, 1, 16, 16),
                  (1, 14, 0, 16, 16, 1), (1, 14, 15, 16, 16, 16)]
        trim_z = [(0, 14, 0, 1, 16, 16), (1, 14, 0, 16, 16, 16)]
        trim_x = [(0, 14, 0, 16, 16, 1), (0, 14, 1, 16, 16, 15), (0, 14, 15, 16, 16, 16)]
        xside = "west"
        foot_x, brace = 2, (4, 16)
    else:
        base_y = [(0, 14, 1, 15, 16, 15)]
        trim_y = [(15, 14, 1, 16, 16, 15), (15, 14, 0, 16, 16, 1), (15, 14, 15, 16, 16, 16),
                  (0, 14, 0, 15, 16, 1), (0, 14, 15, 15, 16, 16)]
        trim_z = [(15, 14, 0, 16, 16, 16), (0, 14, 0, 15, 16, 16)]
        trim_x = [(0, 14, 0, 16, 16, 1), (0, 14, 1, 16, 16, 15), (0, 14, 15, 16, 16, 16)]
        xside = "east"
        foot_x, brace = 12, (0, 12)
    for b in base_y:
        add(b[:3], b[3:], {"up": base, "down": base})
    for b in trim_y:
        add(b[:3], b[3:], {"up": trim, "down": trim})
    for b in trim_z:
        add(b[:3], b[3:], {"north": trim, "south": trim})
    for b in trim_x:
        add(b[:3], b[3:], {xside: trim})
    add((foot_x, 0, 0), (foot_x + 2, 2, 16), {f: base for f in ("down", "up", "north", "south", "west", "east")})
    for zs in (2, 12):
        add((foot_x, 2, zs), (foot_x + 2, 14, zs + 2), {f: base for f in ("north", "south", "west", "east")})
    for zs in (2, 12):
        add((brace[0], 4, zs), (brace[1], 6, zs + 2), {f: base for f in ("down", "up", "north", "south")})
    return els


def table_overlay_element(left):
    f, t = ([1, 16.01, 1], [16, 16.01, 15]) if left else ([0, 16.01, 1], [15, 16.01, 15])
    return element(f, t, {"up": ("#ov", [f[0], 1, t[0], 15])})


def write_framing_table():
    textures = {"base": tex("base/base_oak"), "trim": tex("base/trim_oak"), "particle": tex("base/base_oak")}
    for side, left in (("left", True), ("right", False)):
        model(f"block/framing_table_{side}", {"parent": "minecraft:block/block", "textures": textures,
                                              "elements": table_elements(left)})
        model(f"block/framing_table_overlay_{side}", {
            "parent": "minecraft:block/block", "render_type": "minecraft:translucent",
            "textures": {"ov": tex(f"overlay/shading_worktable_{side}"), "particle": tex("base/base_oak")},
            "elements": [table_overlay_element(left)]})
    # item: both halves side by side, centred on the item origin
    els = table_elements(True, -8) + table_elements(False, 8)
    model("block/framing_table_item", {
        "parent": "minecraft:block/block", "textures": textures, "elements": els,
        "display": {
            "gui": {"rotation": [30, 225, 0], "translation": [0, 0, 0], "scale": [0.33, 0.33, 0.33]},
            "ground": {"rotation": [0, 0, 0], "translation": [0, 3, 0], "scale": [0.125, 0.125, 0.125]},
            "fixed": {"rotation": [0, 0, 0], "translation": [0, 0, 0], "scale": [0.25, 0.25, 0.25]},
            "thirdperson_righthand": {"rotation": [75, 45, 0], "translation": [0, 2.5, 0],
                                      "scale": [0.19, 0.19, 0.19]},
            "firstperson_righthand": {"rotation": [0, 45, 0], "translation": [0, 0, 0], "scale": [0.2, 0.2, 0.2]}}})


# ---------------------------------------------------------------- blockstates
def orientations():
    """(when-conditions list, transform) for every drawer orientation."""
    out = []
    for f in HFACINGS:
        out.append(([{"facing": f}], {"y": HY[f]} if HY[f] else {}))
    for r in range(4):
        tr = {"x": 270}
        if r:
            tr["y"] = r * 90
        out.append(([{"facing": "up"}, {"rotation": str(r)}], tr))
    for r in range(4):
        tr = {"x": 90}
        if r:
            tr["y"] = r * 90
        out.append(([{"facing": "down"}, {"rotation": str(r)}], tr))
    return out


def when(conds):
    return conds[0] if len(conds) == 1 else {"AND": conds}


def drawer_blockstate(block_id, half, base_models):
    """base_models: list of (extra when-conditions, model path); one set per orientation."""
    parts = []
    for conds, tr in orientations():
        for extra, mpath in base_models:
            parts.append({"when": when(conds + extra), "apply": {"model": f"{NS}:block/{mpath}", **tr}})
    for lvl in UPGRADES:
        for conds, tr in orientations():
            parts.append({"when": when(conds + [{"upgrade": lvl}]),
                          "apply": {"model": f"{NS}:block/drawer_overlay_{lvl}_{'half' if half else 'full'}", **tr}})
    return {"multipart": parts}


def write_blockstates():
    def bs(name, obj):
        wjson(A / "blockstates" / f"{name}.json", obj)

    for w in WOODS:
        for n in (1, 2, 4):
            bid = f"{w}_full_drawers_{n}"
            bs(bid, drawer_blockstate(bid, False, [([], bid)]))
        for n in (2, 4):
            bid = f"{w}_half_drawers_{n}"
            bs(bid, drawer_blockstate(bid, True, [([], bid)]))
        bs(f"{w}_trim", {"variants": {"": {"model": f"{NS}:block/{w}_trim"}}})
    for n in (1, 2, 4):
        bs(f"framed_full_drawers_{n}", drawer_blockstate("", False, [([], f"framed_full_drawers_{n}")]))
    for n in (2, 4):
        bs(f"framed_half_drawers_{n}", drawer_blockstate("", True, [([], f"framed_half_drawers_{n}")]))
    bs("framed_trim", {"variants": {"": {"model": f"{NS}:block/framed_trim"}}})
    comp = [([{"front": str(f)}, {"ind": ind}], f"compacting_drawers_3_f{f}_{ind}")
            for f in range(3) for ind in COMP_INDS]
    bs("compacting_drawers_3", drawer_blockstate("", False, comp))
    variants = {}
    for f in HFACINGS:
        variants[f"facing={f}"] = {"model": f"{NS}:block/controller", **({"y": HY[f]} if HY[f] else {})}
    variants["facing=up"] = {"model": f"{NS}:block/controller", "x": 270}
    variants["facing=down"] = {"model": f"{NS}:block/controller", "x": 90}
    bs("controller", {"variants": variants})
    bs("controller_slave", {"variants": {"": {"model": f"{NS}:block/controller_slave"}}})
    parts = []
    for f in HFACINGS:
        for part in ("left", "right"):
            cond = {"AND": [{"facing": f}, {"part": part}]}
            tr = {"y": HY[f]} if HY[f] else {}
            parts.append({"when": cond, "apply": {"model": f"{NS}:block/framing_table_{part}", **tr}})
            parts.append({"when": cond, "apply": {"model": f"{NS}:block/framing_table_overlay_{part}", **tr}})
    bs("framing_table", {"multipart": parts})


# ---------------------------------------------------------------- blocks / items registry
def block_ids():
    """(id, kind) in Java registration order, all woods of each block together."""
    out = []
    for kind, fmt in (("full1", "{w}_full_drawers_1"), ("full2", "{w}_full_drawers_2"),
                      ("full4", "{w}_full_drawers_4"), ("half2", "{w}_half_drawers_2"),
                      ("half4", "{w}_half_drawers_4")):
        out += [(fmt.format(w=w), kind) for w in WOODS]
    out += [("compacting_drawers_3", "comp"), ("controller", "controller"), ("controller_slave", "slave")]
    out += [(f"{w}_trim", "trim") for w in WOODS]
    out += [("framing_table", "table")]
    out += [("framed_full_drawers_1", "framed_full1"), ("framed_full_drawers_2", "framed_full2"),
            ("framed_full_drawers_4", "framed_full4"), ("framed_half_drawers_2", "framed_half2"),
            ("framed_half_drawers_4", "framed_half4"), ("framed_trim", "framed_trim")]
    return out


# id, texture, max stack size or None, extra components
ITEMS = [("upgrade_template", "upgrade_template")]
ITEMS += [(f"upgrade_{u}", f"upgrade_{u}") for u in UPGRADES]
ITEMS += [("upgrade_status_1", "upgrade_status_level1"), ("upgrade_status_2", "upgrade_status_level2"),
          ("upgrade_void", "upgrade_void"),
          ("upgrade_creative_store", "upgrade_creative_store"), ("upgrade_creative_vend", "upgrade_creative_vend"),
          ("upgrade_redstone_combined", "upgrade_redstone_combined"), ("upgrade_redstone_max", "upgrade_redstone_max"),
          ("upgrade_redstone_min", "upgrade_redstone_min"),
          ("upgrade_lock", "drawer_key"), ("shroud_key", "drawer_key_shroud"), ("quantify_key", "drawer_key_quantify"),
          ("personal_key", "drawer_key_personal_default"), ("tape", "tape_roll"),
          ("upgrade_downgrade", "upgrade_downgrade")]


def item_model_for_block(bid, kind):
    if kind in ("full1", "full2", "full4", "half2", "half4", "trim"):
        return f"block/{bid}"
    if kind == "comp":
        return "block/compacting_drawers_3_f0_off"
    if kind == "table":
        return "block/framing_table_item"
    return f"block/{bid}"  # controller, slave, framed_*


def write_items_assets():
    for bid, kind in block_ids():
        wjson(A / "items" / f"{bid}.json", {"model": {"type": "minecraft:model",
                                                     "model": f"{NS}:{item_model_for_block(bid, kind)}"}})
    for iid, t in ITEMS:
        wjson(A / "items" / f"{iid}.json", {"model": {"type": "minecraft:model", "model": f"{NS}:item/{iid}"}})
        wjson(A / "models/item" / f"{iid}.json", {"parent": "minecraft:item/generated",
                                                 "textures": {"layer0": f"{NS}:item/{t}"}})


# ---------------------------------------------------------------- data
HALF_SHAPES = {"north": [0, 0, 0.5, 1, 1, 1], "south": [0, 0, 0, 1, 1, 0.5], "west": [0.5, 0, 0, 1, 1, 1],
               "east": [0, 0, 0, 0.5, 1, 1], "up": [0, 0, 0, 1, 0.5, 1], "down": [0, 0.5, 0, 1, 1, 1]}
FACING6 = ["north", "south", "west", "east", "up", "down"]


def block_decl(bid, kind):
    stone = kind in ("comp", "controller", "slave")
    hardness = 2.5 if kind == "table" else 5.0
    props = {"hardness": hardness, "explosion_resistance": hardness,
             "sounds": "minecraft:stone" if stone else "minecraft:oak_planks"}
    if stone:
        props["requires_tool"] = True
    half = kind in ("half2", "half4", "framed_half2", "framed_half4")
    if half or kind == "table":
        props["occludes"] = False
    if kind.startswith("framed"):
        props["render_shape"] = "ENTITYBLOCK_ANIMATED"
    d = {"template": "minecraft:stone" if stone else "minecraft:oak_planks", "properties": props}
    drawer_props = {
        "facing": {"type": "enum", "values": FACING6},
        "rotation": {"type": "enum", "values": ["0", "1", "2", "3"]},
        "upgrade": {"type": "enum", "values": ["none"] + UPGRADES}}
    default = {"facing": "north", "rotation": "0", "upgrade": "none"}
    if kind in ("full1", "full2", "full4", "half2", "half4", "comp") or kind.startswith("framed_full") \
            or kind.startswith("framed_half"):
        sp = dict(drawer_props)
        if kind == "comp":
            sp["front"] = {"type": "enum", "values": ["0", "1", "2"]}
            sp["ind"] = {"type": "enum", "values": COMP_INDS}
            default.update(front="0", ind="off")
        d["state_properties"] = sp
        d["default_state"] = default
        if half:
            d["shapes"] = {"properties": ["facing"], "values": {k: [v] for k, v in HALF_SHAPES.items()}}
    elif kind == "controller":
        d["state_properties"] = {"facing": {"type": "enum", "values": FACING6}}
        d["default_state"] = {"facing": "north"}
    elif kind == "table":
        d["state_properties"] = {"facing": {"type": "enum", "values": HFACINGS_ORDER},
                                 "part": {"type": "enum", "values": ["left", "right"]}}
        d["default_state"] = {"facing": "north", "part": "left"}
    return d


HFACINGS_ORDER = ["north", "south", "west", "east"]


def write_declarations():
    for bid, kind in block_ids():
        wjson(D / "sunrise/block" / f"{bid}.json", block_decl(bid, kind))
    for iid, _ in ITEMS:
        d = {"template": "minecraft:paper"}
        if iid == "tape":
            d["max_stack_size"] = 1
            d["components"] = {"minecraft:max_damage": 8}
        wjson(D / "sunrise/item" / f"{iid}.json", d)
    items = [f"{NS}:{b}" for b, _ in block_ids()] + [f"{NS}:{i}" for i, _ in ITEMS]
    wjson(D / "sunrise/creative_tab/main.json", {
        "title": "itemGroup.storagedrawers", "icon": f"{NS}:oak_full_drawers_2", "items": items})


def write_loot():
    for bid, kind in block_ids():
        entry = {"type": "minecraft:item", "name": f"{NS}:{bid}"}
        if kind == "table":
            entry = {"type": "minecraft:item",
                     "condition": {"type": "minecraft:match_block", "blocks": f"{NS}:{bid}",
                                   "state": {"part": "left"}},
                     "name": f"{NS}:{bid}"}
        wjson(D / "loot_table/blocks" / f"{bid}.json", {
            "type": "minecraft:block",
            "pools": [{"condition": {"type": "minecraft:survives_explosion"}, "entries": [entry], "rolls": 1}],
            "random_sequence": f"{NS}:blocks/{bid}"})


def write_tags():
    ids = block_ids()
    axe = [f"{NS}:{b}" for b, k in ids if k not in ("comp", "controller", "slave")]
    pick = [f"{NS}:{b}" for b, k in ids if k in ("comp", "controller", "slave")]
    wjson(MOD / "data/minecraft/tags/block/mineable/axe.json", {"values": axe})
    wjson(MOD / "data/minecraft/tags/block/mineable/pickaxe.json", {"values": pick})
    basic = [f"{NS}:{b}" for b, k in ids if k in ("full1", "full2", "full4", "half2", "half4")]
    wjson(D / "tags/item/drawers.json", {"values": basic})
    other = [f"{NS}:compacting_drawers_3"] + [f"{NS}:{b}" for b, k in ids if k.startswith("framed_") and "trim" not in k]
    wjson(D / "tags/item/non_basic_drawers.json", {"values": other})


# ---------------------------------------------------------------- recipes
def shaped(name, pattern, key, result, count=1, category="misc"):
    obj = {"type": "minecraft:crafting_shaped", "category": category, "key": key, "pattern": pattern,
           "result": {"id": result} if count == 1 else {"count": count, "id": result}}
    wjson(D / "recipe" / f"{name}.json", obj)


def shapeless(name, ingredients, result, category="misc"):
    wjson(D / "recipe" / f"{name}.json", {"type": "minecraft:crafting_shapeless", "category": category,
                                         "ingredients": ingredients, "result": {"id": result}})


def write_recipes():
    mc = "minecraft:"
    stick, chest = mc + "stick", mc + "chest"
    for w in WOODS:
        planks, slab = f"{mc}{w}_planks", f"{mc}{w}_slab"
        k = {"x": planks, "y": chest}
        shaped(f"{w}_full_drawers_1", ["xxx", " y ", "xxx"], k, f"{NS}:{w}_full_drawers_1", 1, "building")
        shaped(f"{w}_full_drawers_2", ["xyx", "xxx", "xyx"], k, f"{NS}:{w}_full_drawers_2", 2, "building")
        shaped(f"{w}_half_drawers_2", ["xyx", "xxx", "xyx"], {"x": slab, "y": chest}, f"{NS}:{w}_half_drawers_2", 2,
               "building")
        shaped(f"{w}_full_drawers_4", ["yxy", "xxx", "yxy"], k, f"{NS}:{w}_full_drawers_4", 4, "building")
        shaped(f"{w}_half_drawers_4", ["yxy", "xxx", "yxy"], {"x": slab, "y": chest}, f"{NS}:{w}_half_drawers_4", 4,
               "building")
        shaped(f"{w}_trim", ["xyx", "yyy", "xyx"], {"x": stick, "y": planks}, f"{NS}:{w}_trim", 4, "building")
    drawers = f"#{NS}:drawers"
    shaped("compacting_drawers_3", ["xxx", "zwz", "xyx"],
           {"x": mc + "stone", "y": mc + "iron_ingot", "z": mc + "piston", "w": drawers},
           f"{NS}:compacting_drawers_3", 1, "building")
    shaped("controller", ["xxx", "yzy", "xwx"],
           {"x": mc + "stone", "y": mc + "comparator", "z": drawers, "w": mc + "diamond"}, f"{NS}:controller", 1,
           "building")
    shaped("controller_slave", ["xxx", "yzy", "xwx"],
           {"x": mc + "stone", "y": mc + "comparator", "z": drawers, "w": mc + "gold_ingot"},
           f"{NS}:controller_slave", 1, "building")
    sticks8 = ["xxx", "xyx", "xxx"]
    shaped("upgrade_template", sticks8, {"x": stick, "y": drawers}, f"{NS}:upgrade_template", 2)
    shaped("upgrade_template_from_special_drawer", sticks8, {"x": stick, "y": f"#{NS}:non_basic_drawers"},
           f"{NS}:upgrade_template", 1)
    tpl = f"{NS}:upgrade_template"
    ring = ["xyx", "yzy", "xyx"]
    for u, mat in (("iron", "iron_ingot"), ("gold", "gold_ingot"), ("obsidian", "obsidian"),
                   ("diamond", "diamond"), ("emerald", "emerald")):
        shaped(f"upgrade_{u}", ring, {"x": mc + mat, "y": stick, "z": tpl}, f"{NS}:upgrade_{u}")
    shaped("upgrade_downgrade", ring, {"x": mc + "flint", "y": stick, "z": tpl}, f"{NS}:upgrade_downgrade")
    shaped("upgrade_status_1", ["wyw", "yzy", "xyx"],
           {"w": mc + "redstone_torch", "x": mc + "redstone", "y": stick, "z": tpl}, f"{NS}:upgrade_status_1",
           1, "redstone")
    shaped("upgrade_status_2", ["wyw", "yzy", "xyx"],
           {"w": mc + "comparator", "x": mc + "redstone", "y": stick, "z": tpl}, f"{NS}:upgrade_status_2", 1,
           "redstone")
    shaped("upgrade_lock", ["xy ", " y ", " z "],
           {"x": mc + "gold_nugget", "y": mc + "gold_ingot", "z": tpl}, f"{NS}:upgrade_lock")
    shaped("upgrade_void", ["yyy", "xzx", "yyy"], {"x": mc + "obsidian", "y": stick, "z": tpl},
           f"{NS}:upgrade_void")
    rk = {"x": mc + "redstone", "y": stick, "z": tpl}
    shaped("upgrade_redstone_combined", ring, rk, f"{NS}:upgrade_redstone_combined", 1, "redstone")
    shaped("upgrade_redstone_max", ["xxx", "yzy", "yyy"], rk, f"{NS}:upgrade_redstone_max", 1, "redstone")
    shaped("upgrade_redstone_min", ["yyy", "yzy", "xxx"], rk, f"{NS}:upgrade_redstone_min", 1, "redstone")
    lock = f"{NS}:upgrade_lock"
    shapeless("shroud_key", [lock, mc + "ender_eye"], f"{NS}:shroud_key")
    shapeless("personal_key", [lock, mc + "name_tag"], f"{NS}:personal_key")
    shapeless("quantify_key", [lock, mc + "writable_book"], f"{NS}:quantify_key")
    shaped("tape", [" x ", "yyy"], {"x": mc + "slime_ball", "y": mc + "paper"}, f"{NS}:tape")
    shaped("framing_table", ["xxx", "x x"], {"x": f"{NS}:oak_trim"}, f"{NS}:framing_table", 1, "building")
    planks, slabs = "#minecraft:planks", "#minecraft:wooden_slabs"
    fk = {"x": stick, "y": chest}
    shaped("framed_full_drawers_1", ["xxx", " y ", "xxx"], fk, f"{NS}:framed_full_drawers_1", 1, "building")
    shaped("framed_full_drawers_2", ["xyx", "xzx", "xyx"], {**fk, "z": planks}, f"{NS}:framed_full_drawers_2", 2,
           "building")
    shaped("framed_half_drawers_2", ["xyx", "xzx", "xyx"], {**fk, "z": slabs}, f"{NS}:framed_half_drawers_2", 2,
           "building")
    shaped("framed_full_drawers_4", ["yxy", "xzx", "yxy"], {**fk, "z": planks}, f"{NS}:framed_full_drawers_4", 4,
           "building")
    shaped("framed_half_drawers_4", ["yxy", "xzx", "yxy"], {**fk, "z": slabs}, f"{NS}:framed_half_drawers_4", 4,
           "building")
    shaped("framed_trim", ["yxy", "xyx", "yxy"], {"x": stick, "y": planks}, f"{NS}:framed_trim", 4, "building")


RECIPE_NOTES = """# Recipe notes (generated by tools/make_content.py)

Every recipe of ModRecipes.java became a plain 26.3 recipe in data/storagedrawers/recipe/. Ore dictionary names:
plankWood -> #minecraft:planks, slabWood -> #minecraft:wooden_slabs, stickWood -> minecraft:stick,
chestWood -> minecraft:chest, drawerBasic -> #storagedrawers:drawers (all 30 wood full/half drawers),
ingotIron/ingotGold/gemDiamond/gemEmerald/dustRedstone/nuggetGold/slimeball -> the vanilla items.

Things that cannot be plain recipes or differ from Java:
- Per-wood recipes use that wood's planks/slab (Java matched planks metadata 0..5). big_oak -> dark_oak.
- FallbackShapedOreRecipe (enableFallbackRecipes): oak drawers/trim from ANY plank/slab tag. NOT emitted: it would
  overlap the per-wood recipes (a birch layout would match both and could yield oak). Only matters for modded planks.
- TemplateRecipe (8 sticks around ANY ItemDrawers without a "tile" NBT -> 1 upgrade template): emitted as
  upgrade_template_from_special_drawer with centre tag #storagedrawers:non_basic_drawers (compacting + framed drawers).
  Basic drawers use the Java ore recipe (output 2), which in Java shadowed the x1 recipe. The "no tile NBT" check
  (only empty drawers) cannot be expressed; the Rust side may refuse crafting with a drawer holding contents.
- Framing table: Java used GameRegistry.addShapedRecipe with ModBlocks.trim (damage 0 = strict) -> only oak_trim.
- Framed drawers/trim recipes give the empty framed block (materials are set later in the framing table GUI).
- Recipe outputs use the default config values (full 1/2/4 -> 1/2/4, half 2/4 -> 2/4, trim 4, compacting 1).
- Not emitted: dreamcraft/chisel early-outs (GTNH pack replaces recipes), creative upgrades (no recipe in Java),
  sorting upgrade (Refined Relocation only), personal key CoFH variant (needs ThermalFoundation).
- The tape's 8-use durability is the minecraft:max_damage component on its item declaration.
"""


# ---------------------------------------------------------------- lang
LOCALES = {"en_US": "en_us", "de_DE": "de_de", "es_AR": "es_ar", "fr_FR": "fr_fr", "he_IL": "he_il",
           "ja_JP": "ja_jp", "ko_KR": "ko_kr", "pl_PL": "pl_pl", "ru_RU": "ru_ru", "zh_CN": "zh_cn", "zh_TW": "zh_tw"}
JAVA_WOODS = {"oak": "oak", "spruce": "spruce", "birch": "birch", "jungle": "jungle", "acacia": "acacia",
              "big_oak": "dark_oak"}
WOOD_BLOCKS = {"fullDrawers1": "{w}_full_drawers_1", "fullDrawers2": "{w}_full_drawers_2",
               "fullDrawers4": "{w}_full_drawers_4", "halfDrawers2": "{w}_half_drawers_2",
               "halfDrawers4": "{w}_half_drawers_4", "trim": "{w}_trim"}
PLAIN_BLOCKS = {"fullCustom1": "framed_full_drawers_1", "fullCustom2": "framed_full_drawers_2",
                "fullCustom4": "framed_full_drawers_4", "halfCustom2": "framed_half_drawers_2",
                "halfCustom4": "framed_half_drawers_4", "trimCustom": "framed_trim",
                "compDrawers": "compacting_drawers_3", "drawerController": "controller",
                "controllerSlave": "controller_slave", "framingTable": "framing_table"}
ITEM_KEYS = {
    "upgradeTemplate": "upgrade_template", "upgrade.iron": "upgrade_iron", "upgrade.gold": "upgrade_gold",
    "upgrade.obsidian": "upgrade_obsidian", "upgrade.diamond": "upgrade_diamond", "upgrade.emerald": "upgrade_emerald",
    "upgrade.ruby": "upgrade_ruby", "upgrade.tanzanite": "upgrade_tanzanite",
    "upgradeStatus.level1": "upgrade_status_1", "upgradeStatus.level2": "upgrade_status_2",
    "upgradeLock": "upgrade_lock", "upgradeVoid": "upgrade_void",
    "upgradeCreative.store": "upgrade_creative_store", "upgradeCreative.vend": "upgrade_creative_vend",
    "upgradeRedstone.combined": "upgrade_redstone_combined", "upgradeRedstone.max": "upgrade_redstone_max",
    "upgradeRedstone.min": "upgrade_redstone_min", "upgradeDowngrade": "upgrade_downgrade",
    "shroudKey": "shroud_key", "quantifyKey": "quantify_key", "personalKey.default": "personal_key", "tape": "tape"}


def map_key(key):
    m = re.fullmatch(r"tile\.(\w+)\.(oak|spruce|birch|jungle|acacia|big_oak)\.name", key)
    if m and m.group(1) in WOOD_BLOCKS:
        return "block.%s.%s" % (NS, WOOD_BLOCKS[m.group(1)].format(w=JAVA_WOODS[m.group(2)]))
    m = re.fullmatch(r"tile\.(\w+)\.name", key)
    if m and m.group(1) in PLAIN_BLOCKS:
        return "block.%s.%s" % (NS, PLAIN_BLOCKS[m.group(1)])
    m = re.fullmatch(r"item\.storagedrawers\.([\w.]+)\.name", key)
    if m and m.group(1) in ITEM_KEYS:
        return "item.%s.%s" % (NS, ITEM_KEYS[m.group(1)])
    return None


def parse_lang(path):
    out = {}
    for line in path.read_text(encoding="utf-8-sig").splitlines():
        s = line.strip()
        if not s or s.startswith("#") or "=" not in s:
            continue
        k, v = s.split("=", 1)
        out[k.strip()] = v
    return out


def write_lang():
    mapping_lines = []
    for java, new in LOCALES.items():
        src = parse_lang(SRC / "lang" / f"{java}.lang")
        out = {}
        for k, v in src.items():
            nk = map_key(k)
            if nk:
                out[nk] = v
                if java == "en_US":
                    mapping_lines.append(f"{k} -> {nk}")
            else:
                out[k] = v
        if "itemGroup.storageDrawers" in src:
            out["itemGroup.storagedrawers"] = src["itemGroup.storageDrawers"]
            if java == "en_US":
                mapping_lines.append("itemGroup.storageDrawers -> itemGroup.storagedrawers (and kept verbatim)")
        wjson(A / "lang" / f"{new}.json", out)
    header = ("# old 1.7.10 key -> new 26.3 key (from en_US.lang; every other locale maps the same keys).\n"
              "# Keys not listed here are kept verbatim (messages, tooltips, descriptions, GUI, config).\n")
    (MOD / "tools/lang-map.txt").write_text(header + "\n".join(mapping_lines) + "\n", encoding="utf-8")


# ---------------------------------------------------------------- main
def main():
    reset_outputs()
    ntex = copy_textures()
    # The menus the Rust code opens: the drawer screen's 5 upgrade slots, the framing table's 5 slots.
    for menu in ("drawers", "framing_table"):
        mp = D / "sunrise" / "menu" / f"{menu}.json"
        mp.parent.mkdir(parents=True, exist_ok=True)
        mp.write_text(json.dumps({"slots": 5, "data_slots": 0}, indent=2) + chr(10), encoding="utf-8")
    write_templates()
    write_block_models()
    write_blockstates()
    write_items_assets()
    write_declarations()
    write_loot()
    write_tags()
    write_recipes()
    write_lang()
    (MOD / "tools/recipe-notes.md").write_text(RECIPE_NOTES, encoding="utf-8")
    print(f"textures/config files copied: {ntex}")
    for sub in ("models", "blockstates", "items", "lang"):
        print(sub, len(list((A / sub).rglob("*.json"))))
    for sub in ("sunrise/block", "sunrise/item", "loot_table/blocks", "recipe", "tags/item"):
        print("data", sub, len(list((D / sub).rglob("*.json"))))


if __name__ == "__main__":
    sys.exit(main())
