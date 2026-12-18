"""AdvancedAE's formed Quantum Computer looks as AE2-Sunrise-style connected-texture models: textures, models and the 8 blockstates."""

import argparse
import io
import json
import sys
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
INPUTS = Path(__file__).resolve().parent / "quantum_looks"
AE2_ASSETS = ROOT / "assets" / "ae2"
AAE_ASSETS = ROOT / "assets" / "advanced_ae"
ID = "advanced_ae"
SIDES = ("north", "south", "east", "west", "up", "down")
# Block state bit of each side in the mask N (the order AE2's own blockstates enumerate it in).
BIT = {"north": 1, "south": 2, "east": 4, "west": 8, "up": 16, "down": 32}
KINDS = ("internal", "structure")
# Upstream's animation timings (ticks a frame), all interpolated: internal glow 2 frames, structure glow 12 frames.
FRAMETIME = {"internal": 50, "structure": 25}
FRAMES = {"internal": 2, "structure": 12}
INNER = ("quantum_unit", "quantum_core", "quantum_storage_128", "quantum_storage_256", "data_entangler",
         "quantum_accelerator", "quantum_multi_threader")
CORE = "quantum_core"
STRUCTURE = "quantum_structure"
TOP, BOTTOM, LEFT, RIGHT = 1, 2, 4, 8
# The four 8x8 quarters of a texture: (x, y, horizontal edge bit, vertical edge bit).
QUARTERS = ((0, 0, TOP, LEFT), (8, 0, TOP, RIGHT), (0, 8, BOTTOM, LEFT), (8, 8, BOTTOM, RIGHT))


def face_masks():
    """AE2's face → texture M table: for each N 0..63, the M of each of the six faces."""
    table = []
    for n in range(64):
        path = AE2_ASSETS / "models" / "block" / "hz" / "crafting" / f"unit_{n}.json"
        tex = json.loads(path.read_text())["textures"]
        row = {}
        for side in SIDES:
            name = tex[side]
            prefix = "ae2:block/hz/crafting/unit_"
            if not name.startswith(prefix):
                raise SystemExit(f"{path}: face {side} names {name!r}, expected {prefix}<M>")
            row[side] = int(name[len(prefix):])
        table.append(row)
    return table


def quarter(sheet, qx, qy, flip_x, flip_y):
    part = sheet.crop((qx, qy, qx + 8, qy + 8))
    if flip_x:
        part = part.transpose(Image.FLIP_LEFT_RIGHT)
    if flip_y:
        part = part.transpose(Image.FLIP_TOP_BOTTOM)
    return part


def lay_sides(canvas, sides, m):
    """Lay the sides sheet's quarters over `canvas` for the open edges of texture M."""
    for x, y, h_bit, v_bit in QUARTERS:
        h, v = bool(m & h_bit), bool(m & v_bit)
        if h and v:
            src = (0, 0)
        elif h:
            src = (8, 8)
        elif v:
            src = (0, 8)
        else:
            continue
        part = quarter(sides, src[0], src[1], x == 8, y == 8)
        region = canvas.crop((x, y, x + 8, y + 8))
        canvas.paste(Image.alpha_composite(region, part), (x, y))


def texture(kind, m):
    face = Image.open(INPUTS / f"quantum_{kind}_formed_face.png").convert("RGBA")
    sides = Image.open(INPUTS / f"quantum_{kind}_formed_sides.png").convert("RGBA")
    out = face.copy()
    lay_sides(out, sides, m)
    return out


def lit_texture(kind, m):
    strip = Image.open(INPUTS / f"quantum_{kind}_powered_sides.png").convert("RGBA")
    if strip.size != (16, 16 * FRAMES[kind]):
        raise SystemExit(f"quantum_{kind}_powered_sides.png is {strip.size}, expected 16x{16 * FRAMES[kind]}")
    out = Image.new("RGBA", strip.size, (0, 0, 0, 0))
    for frame in range(FRAMES[kind]):
        canvas = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
        lay_sides(canvas, strip.crop((0, frame * 16, 16, frame * 16 + 16)), m)
        out.paste(canvas, (0, frame * 16))
    return out


def png(image):
    buf = io.BytesIO()
    image.save(buf, "PNG", optimize=True)
    return buf.getvalue()


def dump(obj):
    return (json.dumps(obj, indent=2) + "\n").encode()


def cube_model(kind, row, lit):
    stem = f"quantum_{kind}_lit_" if lit else f"quantum_{kind}_"
    textures = {side: f"{ID}:block/hz/{stem}{row[side]}" for side in SIDES}
    textures["particle"] = textures["north"]
    if not lit:
        model = {"parent": "minecraft:block/cube", "textures": textures}
        if kind == "structure":
            model["render_type"] = "minecraft:translucent"
        return model
    faces = {side: {"texture": f"#{side}", "cullface": side} for side in SIDES}
    return {"render_type": "minecraft:translucent", "textures": textures,
            "elements": [{"from": [0, 0, 0], "to": [16, 16, 16], "faces": faces, "light_emission": 15}]}


def face_lit_model():
    sides = f"{ID}:block/crafting/quantum_internal_powered_animation"
    tb = f"{ID}:block/crafting/quantum_internal_powered_animation_tb"
    textures = {"sides": sides, "tb": tb, "particle": sides}
    faces = {side: {"texture": "#tb" if side in ("up", "down") else "#sides", "cullface": side} for side in SIDES}
    return {"render_type": "minecraft:translucent", "textures": textures,
            "elements": [{"from": [0, 0, 0], "to": [16, 16, 16], "faces": faces, "light_emission": 15}]}


def when(n, **extra):
    cond = {f"side_{side}": "true" if n & BIT[side] else "false" for side in SIDES}
    cond.update(extra)
    return cond


def blockstate(block):
    parts = []
    inner = block != STRUCTURE
    kind = "internal" if inner else "structure"
    core = block == CORE
    unformed = f"{ID}:block/{block}" if core else f"{ID}:block/crafting/{block}"
    parts.append({"when": {"structure": "false"}, "apply": {"model": unformed}})
    for n in range(64):
        if core and n == 0:
            parts.append({"when": {**when(0), "structure": "true", "powered": "false"},
                          "apply": {"model": f"{ID}:block/quantum_core"}})
            parts.append({"when": {**when(0), "structure": "true", "powered": "true"},
                          "apply": {"model": f"{ID}:block/quantum_core_formed_on"}})
            continue
        parts.append({"when": when(n, structure="true"), "apply": {"model": f"{ID}:block/hz/quantum_{kind}_{n}"}})
    for n in range(64):
        if core and n == 0:
            continue
        cond = {**when(n), "structure": "true", "powered": "true"}
        parts.append({"when": cond, "apply": {"model": f"{ID}:block/hz/quantum_{kind}_lit_{n}"}})
    if inner:
        face_when = {"structure": "true", "powered": "true"}
        if core:
            face_when = {"OR": [{**face_when, f"side_{side}": "true"} for side in SIDES]}
        parts.append({"when": face_when, "apply": {"model": f"{ID}:block/hz/quantum_internal_face_lit"}})
    return {"multipart": parts}


def build():
    """Every generated file as {path relative to the repository root: bytes}."""
    masks = face_masks()
    out = {}
    tex = Path("assets") / ID / "textures" / "block" / "hz"
    mod = Path("assets") / ID / "models" / "block" / "hz"
    for kind in KINDS:
        for m in range(16):
            out[tex / f"quantum_{kind}_{m}.png"] = png(texture(kind, m))
            out[tex / f"quantum_{kind}_lit_{m}.png"] = png(lit_texture(kind, m))
            out[tex / f"quantum_{kind}_lit_{m}.png.mcmeta"] = dump(
                {"animation": {"interpolate": True, "frametime": FRAMETIME[kind]}})
        for n in range(64):
            out[mod / f"quantum_{kind}_{n}.json"] = dump(cube_model(kind, masks[n], False))
            out[mod / f"quantum_{kind}_lit_{n}.json"] = dump(cube_model(kind, masks[n], True))
    out[mod / "quantum_internal_face_lit.json"] = dump(face_lit_model())
    for block in INNER + (STRUCTURE,):
        out[Path("assets") / ID / "blockstates" / f"{block}.json"] = dump(blockstate(block))
    return out


def same(path, data, expected):
    if path.suffix == ".png":
        a, b = Image.open(path).convert("RGBA"), Image.open(io.BytesIO(expected)).convert("RGBA")
        return a.size == b.size and a.tobytes() == b.tobytes()
    return data == expected


def write(files, root):
    for rel, data in files.items():
        path = root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)


def check(files):
    bad = []
    for rel, expected in files.items():
        path = ROOT / rel
        if not path.is_file():
            bad.append(f"missing {rel}")
        elif not same(path, path.read_bytes(), expected):
            bad.append(f"differs {rel}")
    known = {ROOT / rel for rel in files}
    for folder, patterns in ((ROOT / "assets" / ID / "textures" / "block" / "hz", ("quantum_*",)),
                             (ROOT / "assets" / ID / "models" / "block" / "hz", ("quantum_*",))):
        for pattern in patterns:
            bad += [f"stale {p.relative_to(ROOT)}" for p in sorted(folder.glob(pattern)) if p not in known]
    if bad:
        print("\n".join(bad))
        raise SystemExit(f"{len(bad)} generated file(s) out of date; run {Path(__file__).name}")
    print(f"ok: {len(files)} files match")


def open_edges(image):
    """Which edges of an AE2 unit texture are drawn as open (dark lines along the middle of the edge)."""
    def mean(points):
        return sum(sum(image.getpixel(p)[:3]) / 3 for p in points) / len(points)
    span = range(4, 12)
    return {TOP: mean([(x, 0) for x in span]), BOTTOM: mean([(x, 15) for x in span]),
            LEFT: mean([(0, y) for y in span]), RIGHT: mean([(15, y) for y in span])}


def selftest():
    units = {m: Image.open(AE2_ASSETS / "textures" / "block" / "hz" / "crafting" / f"unit_{m}.png").convert("RGBA")
             for m in range(16)}
    closed = open_edges(units[0])
    for m, image in units.items():
        for bit, lum in open_edges(image).items():
            dark = lum < closed[bit] * 0.8
            assert dark == bool(m & bit), f"AE2 unit_{m}: edge bit {bit} dark={dark}, expected {bool(m & bit)}"
    masks = face_masks()
    # AE2's table: no neighbour at all is the all-open texture, a full set of neighbours the all-closed one.
    assert all(v == 15 for v in masks[0].values()) and all(v == 0 for v in masks[63].values())
    for kind in KINDS:
        face = Image.open(INPUTS / f"quantum_{kind}_formed_face.png").convert("RGBA")
        sides = Image.open(INPUTS / f"quantum_{kind}_formed_sides.png").convert("RGBA")
        assert texture(kind, 0).tobytes() == face.tobytes()
        full = texture(kind, 15)
        corner = sides.getpixel((0, 0))
        assert corner[3] == 255 and full.getpixel((0, 0)) == corner
        assert full.getpixel((15, 0)) == corner and full.getpixel((0, 15)) == corner and full.getpixel((15, 15)) == corner
        edge = sides.getpixel((12, 8))
        assert texture(kind, TOP).getpixel((12, 0)) == edge
        assert texture(kind, BOTTOM).getpixel((12, 15)) == edge
        side = sides.getpixel((0, 12))
        assert texture(kind, LEFT).getpixel((0, 12)) == side
        assert texture(kind, RIGHT).getpixel((15, 12)) == side
        lit = lit_texture(kind, 0)
        assert lit.getextrema()[3] == (0, 0), "lit texture 0 must be empty"
        assert lit_texture(kind, 15).size == (16, 16 * FRAMES[kind])
    print("selftest ok")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--check", action="store_true", help="fail if the committed output differs from a regeneration")
    parser.add_argument("--selftest", action="store_true", help="check the mapping against AE2's own textures")
    args = parser.parse_args()
    if args.selftest:
        selftest()
    files = build()
    if args.check:
        check(files)
    elif not args.selftest:
        write(files, ROOT)
        print(f"wrote {len(files)} files")


if __name__ == "__main__":
    sys.exit(main())
