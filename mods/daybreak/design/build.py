"""Builds design/out/daybreak-mockup.html: one file, with the game's own font, icons and a screenshot inlined.
The output holds Mojang's art, so it stays on this computer (design/out is git-ignored)."""
import base64, glob, pathlib, sys
here = pathlib.Path(__file__).parent
tex = pathlib.Path(sys.argv[1]); shot = pathlib.Path(sys.argv[2])
items = "compass_20 clock_20 comparator diamond_chestplate diamond_pickaxe iron_helmet iron_boots potion potion_overlay golden_carrot ender_eye recovery_compass_16 spyglass".split()
files = {"font": tex / "font/ascii.png"}
files |= {i: tex / f"item/{i}.png" for i in items}
files |= {"torch": tex / "block/torch.png", "sunflower": tex / "block/sunflower_front.png"}
files |= {e: tex / f"mob_effect/{e}.png" for e in ("speed", "fire_resistance")}
for n in "hotbar hotbar_selection crosshair food_empty food_full food_half armor_full armor_half armor_empty experience_bar_background experience_bar_progress".split():
    files[n] = tex / f"gui/sprites/hud/{n}.png"
for n in ("container", "full", "half"):
    files["heart_" + n] = tex / f"gui/sprites/hud/heart/{n}.png"
uri = lambda p, m: f"data:{m};base64," + base64.b64encode(p.read_bytes()).decode()
assets = {k: uri(p, "image/png") for k, p in files.items()}
assets["bg"] = uri(shot, "image/jpeg")
import json
html = (here / "mockup.html").read_text()
html = html.replace("/*DRAW*/", (here / "draw.js").read_text()).replace("/*APP*/", (here / "app.js").read_text()).replace("/*ASSETS*/", "const ASSETS=" + json.dumps(assets))
out = here / "out"; out.mkdir(exist_ok=True)
(out / "daybreak-mockup.html").write_text(html)
print(out / "daybreak-mockup.html", len(html) // 1024, "KB")