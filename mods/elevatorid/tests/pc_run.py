"""Elevator in-game tests on the Windows PC: own profile dir, own control socket, offscreen, scratch world."""
import os, subprocess, sys, time, json
from pathlib import Path
root = Path(__file__).resolve().parent
client = Path(sys.argv[1])
home = root / "game"; home.mkdir(exist_ok=True)
shots = root / "shots"; shots.mkdir(exist_ok=True)
socket = home / "ctl.json"
ctl = client.parent / "sunrise-ctl.exe"
if not ctl.is_file():
    ctl = Path("Z:/Sunrise/launcher/versions/dev-2026-12-02-814d486/sunrise-ctl.exe")
bash = Path("C:/Program Files/Git/bin/bash.exe")
resources = Path("Z:/AE2Converter-build/shared-res/26.3")
opts = ["renderDistance:8", "simulationDistance:8", "enableVsync:false", "maxFps:60", "pauseOnLostFocus:false", "showSubtitles:true"]
opts += [f"soundCategory_{c}:0.0" for c in "music record weather hostile neutral player ambient voice ui".split()]
opts += ["soundCategory_master:0.05", "soundCategory_block:1.0"]
(home / "options.txt").write_text("\n".join(opts) + "\n", encoding="ascii")
(home / "sunrise-mods.txt").write_text("mod.elevatorid:true\n", encoding="ascii")
env = os.environ | {"SUNRISE_CONTROL": str(socket), "CTL": str(ctl), "SHOTS": shots.as_posix()}

def session(name, script, extra=None):
    if socket.exists(): socket.unlink()
    launch = [str(client), "--resources", str(resources), "--game-dir", str(home), "--home", str(home),
              "--world", "ElevatorPC", "--seed", "1205", "--creative", "--control", "--control-socket", str(socket), "--offscreen", "--width", "1280", "--height", "720"]
    with (root / f"{name}.game.out").open("w") as out, (root / f"{name}.game.err").open("w") as err:
        game = subprocess.Popen(launch, cwd=home, env=env, stdout=out, stderr=err, creationflags=subprocess.CREATE_NO_WINDOW)
        try:
            deadline = time.monotonic() + 240
            while not socket.is_file():
                if game.poll() is not None or time.monotonic() > deadline: raise RuntimeError(f"{name}: no socket")
                time.sleep(1)
            r = subprocess.run([str(bash), str(root / script)], cwd=root, env=env | (extra or {}),
                               capture_output=True, text=True, timeout=900)
            (root / f"{name}.out").write_text(r.stdout + r.stderr, encoding="utf-8")
            print(f"== {name}"); print("\n".join(l for l in r.stdout.splitlines() if l.startswith(("PASS", "FAIL", "==", "  "))))
        finally:
            subprocess.run([str(ctl), "--socket", str(socket), "quit"], capture_output=True, timeout=60)
            try: game.wait(60)
            except subprocess.TimeoutExpired: game.kill()

steps = sys.argv[2:] or ["ingame", "evidence", "audit1", "audit2"]
for s in steps:
    if s == "audit2":
        cfg = next(home.rglob("elevatorid-common.toml"))
        cfg.write_text("[General]\nsameColor = true\nrange = 6\nactivationRange = 2\nprecisionTarget = false\nmobSpawn = true\n"
                       "resetPitchNormal = true\nresetPitchDirectional = false\nuseXP = true\nXPPointsAmount = 3\n", encoding="ascii")
        session(s, "audit.sh", {"PHASE": "2"})
    elif s == "audit1": session(s, "audit.sh", {"PHASE": "1"})
    elif s in ("spawn1", "spawn2"):
        cfgs = list(home.rglob("elevatorid-common.toml"))
        if s == "spawn2":
            cfgs[0].write_text(cfgs[0].read_text().replace("mobSpawn = false", "mobSpawn = true"), encoding="ascii")
        session(s, "spawn.sh", {"CFG": str(cfgs[0]) if cfgs else ""})
    else: session(s, f"{s}.sh")
