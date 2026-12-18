#!/usr/bin/env python3
"""Self-check of the generated content: python tools/check_content.py (exit code = number of problems)."""
import json
import sys
from pathlib import Path

MOD = Path(__file__).resolve().parent.parent
A = MOD / "assets/storagedrawers"
D = MOD / "data/storagedrawers"
NS = "storagedrawers"
VANILLA_ASSETS = Path("Z:/AE2Converter-build/shared-res/26.3/assets/minecraft")
problems = []


def bad(msg):
    problems.append(msg)


def load(p):
    return json.loads(p.read_text(encoding="utf-8"))


def model_exists(ref):
    ns, _, path = ref.partition(":") if ":" in ref else ("minecraft", "", ref)
    if ns == NS:
        return (A / "models" / f"{path}.json").exists()
    if ns == "minecraft":
        return (VANILLA_ASSETS / "models" / f"{path}.json").exists() or path.startswith("builtin/")
    return False


def texture_exists(ref):
    ns, _, path = ref.partition(":") if ":" in ref else ("minecraft", "", ref)
    if ns == NS:
        return (A / "textures" / f"{path}.png").exists()
    return (VANILLA_ASSETS / "textures" / f"{path}.png").exists()


blocks = sorted(p.stem for p in (D / "sunrise/block").glob("*.json"))
items = sorted(p.stem for p in (D / "sunrise/item").glob("*.json"))
en = load(A / "lang/en_us.json")

# models: parents and textures
for p in sorted((A / "models").rglob("*.json")):
    m = load(p)
    rel = p.relative_to(A / "models")
    if "parent" in m and not model_exists(m["parent"]):
        bad(f"{rel}: parent {m['parent']} missing")
    for k, v in m.get("textures", {}).items():
        if not v.startswith("#") and not texture_exists(v):
            bad(f"{rel}: texture {k}={v} missing")
    # every #var used by faces must resolve through own or parent textures
    own = set(m.get("textures", {}))
    parent = m.get("parent", "")
    if parent.startswith(NS + ":"):
        own |= set(load(A / "models" / (parent.split(":", 1)[1] + ".json")).get("textures", {}))
    for el in m.get("elements", []):
        for face, f in el["faces"].items():
            t = f["texture"]
            if t.startswith("#") and t[1:] not in own:
                # a template: variable supplied by children; only fine for template files
                if "template" not in p.name:
                    bad(f"{rel}: unresolved {t}")

# blockstates
for p in sorted((A / "blockstates").glob("*.json")):
    s = load(p)
    refs = []
    for v in s.get("variants", {}).values():
        refs += [v["model"]] if isinstance(v, dict) else [x["model"] for x in v]
    for part in s.get("multipart", []):
        a = part["apply"]
        refs += [a["model"]] if isinstance(a, dict) else [x["model"] for x in a]
    for r in refs:
        if not model_exists(r):
            bad(f"blockstate {p.name}: model {r} missing")
if sorted(p.stem for p in (A / "blockstates").glob("*.json")) != blocks:
    bad("blockstates and block declarations differ")

# items assets
for i in blocks + items:
    p = A / "items" / f"{i}.json"
    if not p.exists():
        bad(f"items/{i}.json missing")
    elif not model_exists(load(p)["model"]["model"]):
        bad(f"items/{i}.json: model missing")

# lang
for b in blocks:
    if f"block.{NS}.{b}" not in en:
        bad(f"lang: block.{NS}.{b}")
    if not (D / "loot_table/blocks" / f"{b}.json").exists():
        bad(f"loot table for {b}")
for i in items:
    if f"item.{NS}.{i}" not in en:
        bad(f"lang: item.{NS}.{i}")
if "itemGroup.storagedrawers" not in en:
    bad("lang: itemGroup.storagedrawers")

# creative tab, recipes, tags
tab = load(D / "sunrise/creative_tab/main.json")
known = {f"{NS}:{x}" for x in blocks + items}
for i in tab["items"]:
    if i not in known:
        bad(f"creative tab: {i}")
if set(tab["items"]) != known:
    bad("creative tab does not list every block and item")
for p in sorted((D / "recipe").glob("*.json")):
    r = load(p)
    rid = r["result"]["id"]
    if rid not in known:
        bad(f"recipe {p.name}: result {rid}")
    ing = list(r.get("key", {}).values()) + r.get("ingredients", [])
    for v in ing:
        if v.startswith(NS + ":") and v not in known:
            bad(f"recipe {p.name}: ingredient {v}")
        if v.startswith("#" + NS + ":") and not (D / "tags/item" / (v.split(":", 1)[1] + ".json")).exists():
            bad(f"recipe {p.name}: tag {v}")
for p in list((D / "tags").rglob("*.json")) + list((MOD / "data/minecraft/tags/block/mineable").glob("*.json")):
    for v in load(p)["values"]:
        if v not in known:
            bad(f"tag {p.name}: {v}")

if problems:
    print("\n".join(problems))
print(f"{len(problems)} problems; {len(blocks)} blocks, {len(items)} items")
sys.exit(len(problems))
