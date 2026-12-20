"""Iron Furnaces config migration on the PC: an old release's flat config/ironfurnaces.toml (no ironfurnaces-common.toml)
is carried into the new Java-format file, clamped to the ranges, and the old file is kept. Run with
game.ps1 -Test suite_migrate.py -OldConfig old-config.toml."""
import sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ifc import *
INST = os.environ['IF_INSTANCE']
CFG = f'{INST}/config'
print('open', res('open ' + os.environ.get('IF_WORLD', 'IFMigrate') + ' 814486 creative', timeout=300)); res('wait-ready 300', timeout=320)
for c in ('time set day', 'gamerule advance_time false', 'difficulty peaceful', 'weather clear', 'gamerule spawn_mobs false',
          'effect give @s minecraft:instant_health 1 10'):
    cmd(c)
Y = 120
res(f'tp 0.5 {Y + 2} 4.5'); wait(40); res('wait-ready 120', timeout=150)
cmd(f'fill -20 {Y} -10 20 {Y+4} 10 air'); cmd(f'fill -20 {Y-1} -10 20 {Y-1} 10 minecraft:smooth_stone')
res(f'tp 0.5 {Y} 4.5'); wait(20)
T = ['iron', 'gold', 'vibranium', 'diamond']
P = {t: (-6 + 3 * i, Y, 0) for i, t in enumerate(T)}
for t in T:
    cmd(f'setblock {P[t][0]} {Y} 0 ironfurnaces:{t}_furnace[facing=south]', True)
wait(5)
old = open(f'{CFG}/ironfurnaces.toml').read()
check('the old ironfurnaces.toml is kept', 'iron_furnace.speed = 100' in old)
new_path = f'{CFG}/ironfurnaces-common.toml'
check('the game wrote ironfurnaces-common.toml', os.path.exists(new_path))
new = open(new_path).read() if os.path.exists(new_path) else ''
print(new)
def leaf(table, key):
    sect = new.split(f'[{table}]', 1)[1] if f'[{table}]' in new else ''
    for line in sect.splitlines()[1:]:
        line = line.strip()
        if line.startswith('['): break
        if line.startswith(key + ' ='): return line.split('=', 1)[1].strip()
check('the new file has the Java layout (sections, comments, ranges)', '[furnaces.iron_furnace]' in new and '# Range: 2 ~ 72000' in new)
check('iron_furnace.speed 100 carried over', leaf('furnaces.iron_furnace', 'speed') == '100', leaf('furnaces.iron_furnace', 'speed'))
check('gold_furnace.speed 1 clamped to the range minimum 2', leaf('furnaces.gold_furnace', 'speed') == '2', leaf('furnaces.gold_furnace', 'speed'))
check('vibranium_furnace.mult 8 and speed 200 carried over', leaf('modded_furnaces.vibranium_furnace', 'mult') == '8' and leaf('modded_furnaces.vibranium_furnace', 'speed') == '200')
check('misc.lightupdates true carried over', leaf('misc.misc', 'lightupdates') == 'true')
check('diamond_furnace.tier at the old default (1) takes the current default 2', leaf('furnaces.diamond_furnace', 'tier') == '2')
for t in T:
    cmd(f'item replace block {P[t][0]} {Y} 0 container.0 with minecraft:raw_iron 64', True)
for t in T:
    cmd(f'item replace block {P[t][0]} {Y} 0 container.1 with minecraft:coal_block 64', True)
def out(t):
    sl = res(f'container {P[t][0]} {Y} 0').get('slots', [])
    return sl[2]['count'] if len(sl) > 2 and sl[2] else 0
t0 = ticks(); wait(300); t1 = ticks()
a = {t: out(t) for t in T}
print('at', t1 - t0, a)
check(f'the game uses the carried speed: Iron 100 ticks ({a["iron"]} in {t1 - t0})', abs(a['iron'] - (t1 - t0) / 100) <= 1.2)
check(f'Gold at the clamped speed 2: all 64 smelted in {t1 - t0} ticks ({a["gold"]})', a['gold'] == 64)
check(f'Vibranium (speed 200 carried) smelts 8 at once: {a["vibranium"]} after {t1 - t0} ticks', a['vibranium'] == 8 * ((t1 - t0) // 200))
x, y, z = P['iron']
st = res(f'block {x} {y} {z}')['state']; l = res(f'light {x} {y} {z} {x} {y} {z}')
print('light', st, l)
check('lightupdates carried: a lit furnace gives no light', 'lit=true' in st and l.get('block') == '0', (st, l))
finish()
