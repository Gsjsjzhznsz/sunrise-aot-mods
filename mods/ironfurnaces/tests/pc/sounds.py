"""Furnace sounds (BlockIronFurnaceBase.animateTick): a lit furnace crackles; Blasting and Smoking augments play the
blast furnace's crackle and the smoker's smoke. Status 'sounds.events' lists the sounds holding mixer channels."""
import sys, os, json
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ifc import *
WORLD = os.environ.get('IF_WORLD', 'IFSound')
print('open', res(f'open {WORLD} 814486 creative', timeout=300)); res('wait-ready 300', timeout=320)
for c in ('time set day', 'gamerule advance_time false', 'difficulty peaceful', 'weather clear', 'gamerule spawn_mobs false',
          'gamerule fall_damage false', 'effect give @s minecraft:instant_health 1 10'):
    cmd(c)
Y = 120
res(f'tp 0.5 {Y + 2} 4.5'); wait(40); res('wait-ready 120', timeout=150)
cmd(f'fill -20 {Y} -10 20 {Y+4} 10 air'); cmd(f'fill -20 {Y-1} -10 20 {Y-1} 10 minecraft:smooth_stone')
res(f'tp 0.5 {Y} 3.5'); wait(20)
print('no vanilla furnaces near:', res(f'find-block minecraft:furnace'))
F = {'plain': (-4, None), 'blast': (0, 'augment_blasting'), 'smoke': (4, 'augment_smoking')}
for n, (x, aug) in F.items():
    cmd(f'setblock {x} {Y} 0 ironfurnaces:iron_furnace[facing=south]', True)
wait(3)
for n, (x, aug) in F.items():
    if aug:
        cmd(f'item replace block {x} {Y} 0 container.3 with ironfurnaces:{aug} 1', True)
wait(5)
for n, (x, aug) in F.items():
    inp = 'minecraft:beef' if n == 'smoke' else 'minecraft:raw_iron'
    cmd(f'item replace block {x} {Y} 0 container.0 with {inp} 64', True)
    cmd(f'item replace block {x} {Y} 0 container.1 with minecraft:coal_block 64', True)
wait(10)
print('states', [res(f'block {x} {Y} 0')['state'] for n, (x, a) in F.items()])
res(f'look-at-block 0 {Y} 0 south')
seen = {}
for i in range(240):
    st = res('status')
    for ev, k in (st.get('sounds') or {}).get('events', []):
        seen[ev] = seen.get(ev, 0) + 1
    wait(5)
print('sounds seen (polls holding a channel)', json.dumps(seen))
shot('sounds-lit')
def heard(name):
    return any(name in e for e in seen)
check('a lit furnace crackles (minecraft:block.furnace.fire_crackle, Java animateTick)', heard('block.furnace.fire_crackle'), seen)
check('Blasting augment: the blast furnace crackle (block.blastfurnace.fire_crackle)', heard('block.blastfurnace.fire_crackle'), seen)
check('Smoking augment: the smoker smoke (block.smoker.smoke)', heard('block.smoker.smoke'), seen)
finish()
