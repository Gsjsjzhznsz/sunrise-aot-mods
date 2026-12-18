"""The commands menus (`/<ns>`): each mod's `tools/commands-menu/<ns>.json` written as guide pages under
`assets/<ns>/commands/`, which the shared guide mod (guide-fork) reads and shows cut to the player's level.

A mod's content generator wipes `assets/` and calls `install(mod_root, ns)` after writing, so the pages survive a
regeneration. Run alone: `python pages.py <mod_root> <ns>` (or `python pages.py --all` for every mod below).

The data file:
    {"ns": "ae2", "icon": "ae2:controller",
     "title": {"en_us": "...", "es_es": "...", "de_de": "..."},
     "intro": {lang: markdown},
     "commands": [{"id": "channelmode", "usage": "/ae2 channelmode [mode]", "level": 4, "icon": "ae2:fluix_glass_cable",
                   "title": {lang: text}, "body": {lang: markdown},
                   "scene": {"blocks": [[x, y, z, "id[props]"], ...], "yaw": 195, "pitch": 30, "zoom": 4},
                   "items": ["ae2:spatial_storage_cell_2"]}]}
`level` is the operator level the server checks (0: everyone, 2: game masters, 4: owners); `scene` and `items` are
optional (a 3D scene and item pictures under the text). English is required; other languages fall back to it.
"""

import json
import os
import shutil
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
WORKSPACE = os.path.dirname(os.path.dirname(HERE))
LANGS = ["en_us", "es_es", "de_de"]

# Words the pages share, by language.
WORDS = {
    "en_us": {"usage": "Usage", "levels": "Levels: 0 everyone, 1 moderators, 2 game masters, 3 admins, 4 owners."},
    "es_es": {"usage": "Uso", "levels": "Niveles: 0 todos, 1 moderadores, 2 maestros del juego, 3 administradores, 4 dueños."},
    "de_de": {"usage": "Verwendung", "levels": "Stufen: 0 alle, 1 Moderatoren, 2 Spielleiter, 3 Admins, 4 Besitzer."},
}

# Mod folders by namespace, for --all.
MODS = {
    "ae2": "ae2-fork", "tconstruct": "tconstruct-fork", "hostilenetworks": "hostilenetworks-fork",
    "powah": "powah-fork", "enderio": "enderio-fork", "elevatorid": "elevator-fork",
    "ironfurnaces": "ironfurnaces-fork", "apothic_spawners": "apothicspawners-fork",
    "jade": "publish/jade-sunrise", "jei": "publish/jei-sunrise", "ftbquests": "ftbquests-fork",
}


def text(m, lang):
    return m.get(lang) or m["en_us"]


def front(title, level, position, parent=None, icon=None):
    lines = ["---", "navigation:", f"  title: \"{title}\""]
    if parent:
        lines.append(f"  parent: {parent}")
    lines.append(f"  position: {position}")
    if icon:
        lines.append(f"  icon: {icon}")
    lines += [f"level: {level}", "---", ""]
    return "\n".join(lines)


def scene(s):
    out = [f"<GameScene zoom=\"{s.get('zoom', 4)}\" interactive={{true}}>"]
    for b in s["blocks"]:
        x, y, z, block = b[:4]
        out.append(f"  <Block id=\"{block}\" x=\"{x}\" y=\"{y}\" z=\"{z}\" />")
    out.append(f"  <IsometricCamera yaw=\"{s.get('yaw', 195)}\" pitch=\"{s.get('pitch', 30)}\" />")
    out.append("</GameScene>")
    return "\n".join(out)


def pages(data):
    """{relative path: markdown} for every language."""
    files = {}
    for lang in LANGS:
        prefix = "" if lang == "en_us" else f"_{lang}/"
        w = WORDS[lang]
        index = front(text(data["title"], lang), 0, 0, icon=data.get("icon"))
        index += f"# {text(data['title'], lang)}\n\n{text(data['intro'], lang)}\n\n<SubPages />\n\n*{w['levels']}*\n"
        files[prefix + "index.md"] = index
        for n, c in enumerate(data.get("commands", [])):
            title = text(c["title"], lang)
            md = front(title, c.get("level", 0), n + 1, parent="index.md", icon=c.get("icon"))
            md += f"# {title}\n\n**{w['usage']}:** `{c['usage']}`\n\n{text(c['body'], lang)}\n"
            if c.get("scene"):
                md += "\n" + scene(c["scene"]) + "\n"
            if c.get("items"):
                md += "\n<Row>\n" + "".join(f"  <ItemImage id=\"{i}\" scale=\"2\" />\n" for i in c["items"]) + "</Row>\n"
            files[prefix + f"{c['id']}.md"] = md
    files["guide.json"] = json.dumps({"title": data["title"]["en_us"], "start": "index.md"}, indent=1)
    return files


def install(mod_root, ns):
    """Writes `assets/<ns>/commands/` from `tools/commands-menu/<ns>.json`; False when the mod has no data file."""
    src = os.path.join(HERE, f"{ns}.json")
    if not os.path.exists(src):
        return False
    with open(src, encoding="utf-8") as f:
        data = json.load(f)
    out = os.path.join(mod_root, "assets", ns, "commands")
    shutil.rmtree(out, ignore_errors=True)
    for rel, md in pages(data).items():
        path = os.path.join(out, *rel.split("/"))
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write(md)
    return True


if __name__ == "__main__":
    if sys.argv[1:] == ["--all"]:
        for ns, folder in MODS.items():
            print(ns, install(os.path.join(WORKSPACE, folder), ns))
    else:
        print(install(sys.argv[1], sys.argv[2]))
