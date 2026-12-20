"""Iron Furnaces config check on the PC: a Java-format config/ironfurnaces-common.toml is read (values, range, light)."""
import sys, os, json
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ifc import *
INST = os.environ['IF_INSTANCE']
print('open', res('open ' + os.environ.get('IF_WORLD', 'IFConfig') + ' 814486 creative', timeout=300)); res('wait-ready 300', timeout=320)
for c in ('time set day', 'gamerule advance_time false', 'difficulty peaceful', 'weather clear', 'gamerule spawn_mobs false',
          'effect give @s minecraft:instant_health 1 10'):
    cmd(c)
Y = 120
res(f'tp 0.5 {Y + 2} 4.5'); wait(40); res('wait-ready 120', timeout=150)
cmd(f'fill -20 {Y} -10 20 {Y+4} 10 air'); cmd(f'fill -20 {Y-1} -10 20 {Y-1} 10 minecraft:smooth_stone')
res(f'tp 0.5 {Y} 4.5'); wait(20)
txt = open(f'{INST}/config/ironfurnaces-common.toml').read()
check('the game keeps the Java-format file it was given (not rewritten)', 'speed = 100' in txt and 'lightupdates = true' in txt)
T = ['iron', 'gold', 'allthemodium', 'vibranium', 'unobtainium', 'million']
P = {t: (-10 + 3 * i, Y, 0) for i, t in enumerate(T)}
for t in T:
    cmd(f'setblock {P[t][0]} {Y} 0 ironfurnaces:{t}_furnace[facing=south]', True)
wait(5)
for t in T:
    cmd(f'item replace block {P[t][0]} {Y} 0 container.0 with minecraft:raw_iron 64', True)
for t in T:
    cmd(f'item replace block {P[t][0]} {Y} 0 container.1 with minecraft:coal_block 64', True)
def out(t):
    sl = res(f'container {P[t][0]} {Y} 0').get('slots', [])
    return sl[2]['count'] if len(sl) > 2 and sl[2] else 0
t0 = ticks(); wait(250); t1 = ticks()
a = {t: out(t) for t in T}
print('at', t1 - t0, a)
check(f'iron_furnace speed = 100 from the file ({a["iron"]} in {t1 - t0} ticks)', abs(a['iron'] - (t1 - t0) / 100) <= 1.2)
check('speed 400 for the modded and Rainbow furnaces: nothing done yet at ~250 ticks', all(a[t] == 0 for t in ('allthemodium', 'vibranium', 'unobtainium', 'million')), a)
wait(260); t2 = ticks()
b = {t: out(t) for t in T}
print('at', t2 - t0, b)
check(f'mult from the file: Allthemodium 16, Vibranium 32, Unobtainium 64 (default), Rainbow 64 after one 400-tick smelt ({b})',
      b['allthemodium'] == 16 and b['vibranium'] == 32 and b['unobtainium'] == 64 and b['million'] == 64)
check(f'gold_furnace speed = 1 is out of range (2 ~ 72000): the default 120 stands ({b["gold"]} in {t2 - t0})', abs(b['gold'] - (t2 - t0) / 120) <= 1.2)
x, y, z = P['iron']
st = res(f'block {x} {y} {z}')['state']; l = res(f'light {x} {y} {z} {x} {y} {z}')
print('light', st, l)
check('misc.lightupdates = true: a lit furnace gives no light', 'lit=true' in st and l.get('block') == '0', (st, l))
finish()
