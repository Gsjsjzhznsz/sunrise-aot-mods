"""Builds the design mockups into design/out/, one self-contained file each, with the game's own font,
icons and a screenshot inlined:
  daybreak-mockup.html    the classic centred menu (mockup.html + draw.js + app.js)
  daybreak-clickgui.html  the floating ClickGUI (clickgui.html + draw.js + clickgui.js)
The output holds Mojang's art, so it stays on this computer (design/out is git-ignored).
Usage: python3 design/build.py <textures dir> <backdrop jpg>"""
import base64, json, pathlib, sys
here = pathlib.Path(__file__).parent
tex = pathlib.Path(sys.argv[1]); shot = pathlib.Path(sys.argv[2])
uri = lambda p, m: f"data:{m};base64," + base64.b64encode(p.read_bytes()).decode()

def hud(files):
    for n in "hotbar hotbar_selection crosshair food_empty food_full food_half armor_full armor_half armor_empty experience_bar_background experience_bar_progress".split():
        files[n] = tex / f"gui/sprites/hud/{n}.png"
    for n in ("container", "full", "half"):
        files["heart_" + n] = tex / f"gui/sprites/hud/heart/{n}.png"
    files |= {e: tex / f"mob_effect/{e}.png" for e in ("speed", "fire_resistance")}
    return files

# The classic menu, unchanged.
items = "compass_20 clock_20 comparator diamond_chestplate diamond_pickaxe iron_helmet iron_boots potion potion_overlay golden_carrot ender_eye recovery_compass_16 spyglass".split()
classic = {"font": tex / "font/ascii.png"}
classic |= {i: tex / f"item/{i}.png" for i in items}
classic |= {"torch": tex / "block/torch.png", "sunflower": tex / "block/sunflower_front.png"}
hud(classic)

# The floating menu: every feature icon from src/features.rs, plus what its HUD previews show.
# Named by the file's own name; block/sunflower_front is "sunflower" as in the classic mockup.
paths = """item/map item/clock_20 item/compass_20 item/comparator item/diamond_chestplate item/bundle item/potion item/potion_overlay
item/hopper item/oak_sign item/iron_sword item/rabbit_foot block/redstone_lamp_on item/bow item/golden_carrot item/paper
item/ender_eye item/recovery_compass_16 item/lantern item/filled_map item/spyglass item/glowstone_dust item/fire_charge
block/glass item/feather item/item_frame item/diamond_pickaxe item/firework_rocket block/torch block/cobblestone block/oak_log""".split()
floating = {"font": tex / "font/ascii.png", "sunflower": tex / "block/sunflower_front.png"}
floating |= {p.split("/")[-1]: tex / f"{p}.png" for p in paths}
hud(floating)

out = here / "out"; out.mkdir(exist_ok=True)
def build(shell, files, parts, name):
    assets = {k: uri(p, "image/png") for k, p in files.items()}
    assets["bg"] = uri(shot, "image/jpeg")
    html = (here / shell).read_text()
    for mark, js in parts.items():
        html = html.replace(mark, (here / js).read_text())
    html = html.replace("/*ASSETS*/", "const ASSETS=" + json.dumps(assets))
    (out / name).write_text(html)
    print(out / name, len(html) // 1024, "KB")

build("mockup.html", classic, {"/*DRAW*/": "draw.js", "/*APP*/": "app.js"}, "daybreak-mockup.html")
build("clickgui.html", floating, {"/*DRAW*/": "draw.js", "/*CLICKGUI*/": "clickgui.js"}, "daybreak-clickgui.html")