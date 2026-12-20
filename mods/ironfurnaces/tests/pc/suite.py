"""Iron Furnaces parity suite on the PC (Dev 814d486): every check prints PASS/FAIL with its numbers."""
import sys, os, json, re, glob, traceback
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ifc import *
WORLD = os.environ.get('IF_WORLD', 'IFTest')
INST = os.environ['IF_INSTANCE']
DATA = 'Z:/AE2Converter-build/tmp/ironfurnaces-parity/data/ironfurnaces/recipe'
print('hello', json.dumps(res('hello'))[:300])
print('open', res(f'open {WORLD} 814486 creative', timeout=300))
print('ready', json.dumps(res('wait-ready 300', timeout=320))[:200])
for c in ('gamemode creative', 'time set day', 'gamerule advance_time false', 'difficulty peaceful', 'weather clear',
          'gamerule random_tick_speed 0', 'gamerule spawn_mobs false', 'effect give @s minecraft:instant_health 1 10',
          'effect give @s minecraft:saturation 60 10', 'gamerule fall_damage false'):
    cmd(c)
Y = 120
# Load the test area first (the spawn may be far away), then build the platform in fills under 32768 blocks.
cmd('gamerule fall_damage false', True)
res(f'tp 0.5 {Y + 2} 0.5'); wait(40)
print('ready at area', json.dumps(res('wait-ready 120', timeout=150))[:200])
for x0 in range(-40, 41, 20):
    x1 = min(x0 + 19, 40)
    cmd(f'fill {x0} {Y} -40 {x1} {Y+6} 30 air')
    cmd(f'fill {x0} {Y-1} -40 {x1} {Y-1} 30 minecraft:smooth_stone')
res(f'tp 0.5 {Y} 0.5'); wait(20)
st = res('status')
print('player at', st.get('pos') or st.get('position') or json.dumps(st)[:300])

def put(x, y, z, slot, item, n=1):
    return cmd(f'item replace block {x} {y} {z} container.{slot} with {item} {n}', True)
def slots(x, y, z):
    return res(f'container {x} {y} {z}').get('slots', [])
def cnt(sl, i):
    return sl[i]['count'] if i < len(sl) and sl[i] else 0
def nbt(x, y, z):
    return ' '.join(call(f'command data get block {x} {y} {z}').get('chat', []))
def energy(x, y, z):
    m = re.search(r'\benergy: (\d+)', nbt(x, y, z))
    return int(m.group(1)) if m else 0
def hold(item):
    cmd('clear @s', True); wait(2)
    cmd(f'give @s {item}', True)
    for _ in range(10):
        wait(2)
        r = res(f'select {item}')
        held = (res('status').get('held') or {}).get('item')
        if held == item:
            return True
    print('could not hold', item, r)
    return False
def iname(e):
    i = e.get('item')
    return i.get('item') if isinstance(i, dict) else i
def icount(e):
    i = e.get('item')
    return i.get('count', 1) if isinstance(i, dict) else e.get('count', 1)
def near(v, want, tol=1):
    return abs(v - want) <= tol
def section(fn):
    print('==', fn.__name__, flush=True)
    try:
        fn()
    except Exception as e:
        traceback.print_exc()
        check(f'{fn.__name__} ran without error', False, repr(e))
    try:
        res('close')
    except Exception:
        pass

TIERS = {'copper': 180, 'iron': 160, 'silver': 140, 'gold': 120, 'diamond': 80, 'emerald': 40, 'crystal': 40,
         'obsidian': 20, 'netherite': 5, 'million': 20, 'allthemodium': 5, 'vibranium': 3, 'unobtainium': 1}
MULT = {'million': 64, 'allthemodium': 16, 'vibranium': 32, 'unobtainium': 64}
POS = {}

def tiers():
    for i, t in enumerate(TIERS):
        x = -26 + 2 * i
        POS[t] = (x, Y, -6)
        r = cmd(f'setblock {x} {Y} -6 ironfurnaces:{t}_furnace[facing=south]', True)
        wait(2)
        b = res(f'block {x} {Y} -6')
        check(f'{t}_furnace places (state {b.get("state")})', b.get('block') == f'ironfurnaces:{t}_furnace', b)
    wait(5)
    for t in TIERS:
        put(*POS[t], 0, 'minecraft:raw_iron', 64)
    for t in TIERS:
        put(*POS[t], 1, 'minecraft:coal_block', 64)
    t0 = ticks(); s0 = {t: cnt(slots(*POS[t]), 2) for t in TIERS}
    wait(600)
    t1 = ticks(); s1 = {t: cnt(slots(*POS[t]), 2) for t in TIERS}
    dt = t1 - t0
    print('tiers dt', dt, 'before', s0, 'after', s1)
    for t, speed in TIERS.items():
        made = s1[t] - s0[t]
        if t in MULT or speed <= 5:
            check(f'{t}_furnace smelts all 64 fast (speed {speed}, x{MULT.get(t, 1)})', s1[t] == 64, (s0[t], s1[t]))
        else:
            check(f'{t}_furnace: {speed} ticks a smelt ({made} in {dt} ticks)', near(made, dt / speed, 1.2), made)
    x, y, z = POS['iron']
    b = res(f'block {x} {y} {z}')['state']
    lit = res(f'light {x} {y} {z} {x} {y} {z}'); above = res(f'light {x} {y+1} {z} {x} {y+1} {z}')
    print('light', b, lit, above)
    check('a lit furnace gives block light 14 (Java getLightEmission)', 'lit=true' in b and lit.get('block') == 'e', (b, lit))
    x2 = -26 + 2 * len(TIERS)
    cmd(f'setblock {x2} {Y} -6 ironfurnaces:iron_furnace[facing=south]', True); wait(3)
    l0 = res(f'light {x2} {Y} -6 {x2} {Y} -6')
    check('an unlit furnace gives no light', l0.get('block') == '0', l0)
    # flames, smoke: look at the lit row
    res(f'tp -9.5 {Y} -2.5'); wait(10); res(f'look-at-block -10 {Y} -6 south'); wait(10)
    shot('tiers-lit-1'); wait(3); shot('tiers-lit-2')
    res(f'tp {x + 0.5} {Y} {z + 2.2}'); wait(5); res(f'look-at-block {x} {y} {z} south'); wait(5)
    shot('iron-lit-close-1'); wait(2); shot('iron-lit-close-2'); wait(2); shot('iron-lit-close-3')

def augments():
    rows = [('plain', None, 'minecraft:raw_iron', 'minecraft:coal_block'),
            ('speed', 'augment_speed', 'minecraft:raw_iron', 'minecraft:coal_block'),
            ('fuel', 'augment_fuel', 'minecraft:raw_iron', 'minecraft:coal_block'),
            ('blast', 'augment_blasting', 'minecraft:raw_iron', 'minecraft:coal_block'),
            ('blast_beef', 'augment_blasting', 'minecraft:beef', 'minecraft:coal_block'),
            ('smoke', 'augment_smoking', 'minecraft:beef', 'minecraft:coal_block'),
            ('smoke_iron', 'augment_smoking', 'minecraft:raw_iron', 'minecraft:coal_block'),
            ('plain_sticks', None, 'minecraft:raw_iron', 'minecraft:stick'),
            ('fuel_sticks', 'augment_fuel', 'minecraft:raw_iron', 'minecraft:stick'),
            ('speed_sticks', 'augment_speed', 'minecraft:raw_iron', 'minecraft:stick')]
    slot_of = {'augment_speed': 4, 'augment_fuel': 4, 'augment_blasting': 3, 'augment_smoking': 3}
    A = {}
    for i, (n, aug, inp, fuel) in enumerate(rows):
        A[n] = (-26 + 2 * i, Y, -10)
        cmd(f'setblock {A[n][0]} {Y} -10 ironfurnaces:iron_furnace[facing=south]', True)
    wait(3)
    for n, aug, inp, fuel in rows:
        if aug:
            put(*A[n], slot_of[aug], 'ironfurnaces:' + aug)
    wait(3)
    for n, aug, inp, fuel in rows:
        put(*A[n], 0, inp, 64); put(*A[n], 1, fuel, 64)
    t0 = ticks(); f0 = {n: slots(*A[n]) for n in A}
    wait(800)
    t1 = ticks(); f1 = {n: slots(*A[n]) for n in A}
    dt = t1 - t0
    made = {n: cnt(f1[n], 2) - cnt(f0[n], 2) for n in A}
    used = {n: cnt(f0[n], 1) - cnt(f1[n], 1) for n in A}
    print('augments dt', dt, 'made', made, 'fuel used', used)
    check(f'no augment: 160 ticks a smelt ({made["plain"]} in {dt})', near(made['plain'], dt / 160, 1.2))
    check(f'Speed augment halves it to 80 ({made["speed"]} in {dt})', near(made['speed'], dt / 80, 1.2))
    check(f'Fuel augment slows it to 200 (x1.25) ({made["fuel"]} in {dt})', near(made['fuel'], dt / 200, 1.2))
    check(f'Fuel augment doubles burn time (sticks used {used["fuel_sticks"]} vs {used["plain_sticks"]})',
          used['fuel_sticks'] > 0 and near(used['plain_sticks'] / used['fuel_sticks'], (1 / 160) / (1 / 200) * 2, 0.6))
    check(f'Speed augment halves burn time (sticks used {used["speed_sticks"]} vs {used["plain_sticks"]})',
          near(used['speed_sticks'] / max(1, used['plain_sticks']), 4, 1.0))
    check(f'Blasting augment uses blasting recipes: raw iron at 160 (26.3 blasting cookingtime 200) ({made["blast"]})',
          near(made['blast'], dt / 160, 1.2))
    check('Blasting augment: beef has no blasting recipe, stays raw', made['blast_beef'] == 0 and cnt(f1['blast_beef'], 0) == 64)
    check(f'Smoking augment cooks beef at 160 ({made["smoke"]})', near(made['smoke'], dt / 160, 1.2) and (f1['smoke'][2] or {}).get('item') == 'minecraft:cooked_beef')
    check('Smoking augment: raw iron has no smoking recipe, stays raw', made['smoke_iron'] == 0)
    x, y, z = A['blast']
    print('blast state', res(f'block {x} {y} {z}'))

def generators():
    fuels = {'amethyst_shard': 2000, 'copper_ingot': 500, 'diamond': 25000, 'emerald': 6250, 'gold_ingot': 2000,
             'iron_ingot': 1000, 'lapis_lazuli': 2000, 'nether_star': 50000, 'netherite_ingot': 37500,
             'prismarine_shard': 2000, 'quartz': 2000, 'redstone': 500}
    for f in glob.glob(DATA + '/generator_blasting/*.json'):
        print('recipe', os.path.basename(f), json.load(open(f, encoding='utf-8-sig')))
    G = {}
    for i, fu in enumerate(fuels):
        G[fu] = (-26 + 2 * i, Y, -14)
        cmd(f'setblock {G[fu][0]} {Y} -14 ironfurnaces:gold_furnace[facing=south]', True)
    G['coal'] = (-26 + 2 * len(fuels), Y, -14)
    cmd(f'setblock {G["coal"][0]} {Y} -14 ironfurnaces:gold_furnace[facing=south]', True)
    wait(3)
    for fu in G:
        put(*G[fu], 5, 'ironfurnaces:augment_generator')
        if fu != 'coal':
            put(*G[fu], 3, 'ironfurnaces:augment_blasting')
    wait(5)
    for fu in G:
        put(*G[fu], 6, 'minecraft:' + fu, 1)
    wait(40)
    for fu, at in G.items():
        sl = slots(*at); e = energy(*at); n = nbt(*at)
        recent = re.search(r'GeneratorRecent: (\d+)', n)
        print('gen', fu, cnt(sl, 6), e, recent.group(1) if recent else None)
        want = fuels.get(fu, 1600)
        check(f'generator burns {fu} (recipe energy {want}) into RF', cnt(sl, 6) == 0 and e > 0 and recent and int(recent.group(1)) == want, (cnt(sl, 6), e, recent and recent.group(1)))

def factory_energy():
    gx, gz = -26, -18
    cmd(f'setblock {gx} {Y} {gz} ironfurnaces:diamond_furnace[facing=south]', True)
    cmd(f'setblock {gx} {Y+1} {gz} ironfurnaces:gold_furnace[facing=south]', True)
    wait(3)
    put(gx, Y + 1, gz, 5, 'ironfurnaces:augment_generator'); put(gx, Y, gz, 5, 'ironfurnaces:augment_factory')
    wait(3)
    put(gx, Y + 1, gz, 6, 'minecraft:coal_block', 64)
    wait(100)
    e_gen = energy(gx, Y + 1, gz); e_fac = energy(gx, Y, gz)
    print('generator', e_gen, 'factory', e_fac, nbt(gx, Y, gz)[:400])
    check(f'a generator pushes RF out of its output side (bottom) into a factory below ({e_fac} RF)', e_fac > 0)
    for k in range(6):
        put(gx, Y, gz, 7 + k, 'minecraft:raw_iron', 8)
    wait(300)
    sl = slots(gx, Y, gz)
    outs = [cnt(sl, 13 + k) for k in range(6)]
    print('factory rows', outs, json.dumps(sl)[:600])
    check(f'Diamond factory runs all six rows, as Java tier 2 (outputs {outs})', all(o > 0 for o in outs))
    cmd(f'setblock {gx + 3} {Y} {gz} ironfurnaces:gold_furnace[facing=south]', True); wait(3)
    put(gx + 3, Y, gz, 5, 'ironfurnaces:augment_factory')
    cmd(f'setblock {gx + 3} {Y+1} {gz} ironfurnaces:gold_furnace[facing=south]', True); wait(3)
    put(gx + 3, Y + 1, gz, 5, 'ironfurnaces:augment_generator'); put(gx + 3, Y + 1, gz, 6, 'minecraft:coal_block', 64)
    wait(60)
    for k in range(6):
        put(gx + 3, Y, gz, 7 + k, 'minecraft:raw_iron', 8)
    wait(300)
    sl = slots(gx + 3, Y, gz)
    outs = [cnt(sl, 13 + k) for k in range(6)]
    check(f'Gold factory (tier 1) runs the middle four rows ({outs})', outs[0] == 0 and outs[5] == 0 and all(o > 0 for o in outs[1:5]))
    res(f'tp {gx + 0.5} {Y} {gz + 3}'); wait(5)
    r = res(f'interact {gx} {Y} {gz} south'); wait(10)
    shot('diamond-factory-screen')
    print('screen', json.dumps(res('screen'))[:500])
    res('close')

def upgrades():
    chains = [
        ('minecraft:furnace', [('upgrade_iron', 'iron'), ('upgrade_gold', 'gold'), ('upgrade_diamond', 'diamond'),
                               ('upgrade_emerald', 'emerald'), ('upgrade_obsidian', 'obsidian'), ('upgrade_netherite', 'netherite'),
                               ('upgrade_allthemodium', 'allthemodium'), ('upgrade_vibranium', 'vibranium'),
                               ('upgrade_unobtainium', 'unobtainium')]),
        ('ironfurnaces:diamond_furnace', [('upgrade_crystal', 'crystal'), ('upgrade_obsidian2', 'obsidian')]),
        ('minecraft:furnace', [('upgrade_copper', 'copper'), ('upgrade_silver', 'silver'), ('upgrade_gold2', 'gold')]),
        ('ironfurnaces:copper_furnace', [('upgrade_iron2', 'iron')]),
        ('ironfurnaces:iron_furnace', [('upgrade_silver2', 'silver')]),
    ]
    z = -22
    for i, (start, steps) in enumerate(chains):
        x = -20 + 4 * i
        cmd(f'setblock {x} {Y} {z} {start}[facing=south]', True)
        res(f'tp {x + 0.5} {Y} {z + 2.5}'); wait(5)
        res(f'look-at-block {x} {Y} {z} south'); wait(2)
        if start != 'minecraft:furnace':
            wait(3)
            # Augments first (a blue augment change drops the contents, as Java's currentAugment check), then items.
            put(x, Y, z, 4, 'ironfurnaces:augment_speed'); wait(5)
            put(x, Y, z, 0, 'minecraft:cobblestone', 7)
            wait(3); print('before upgrades', start, slots(x, Y, z)[:8])
        prev = start
        for item, to in steps:
            if not hold('ironfurnaces:' + item):
                check(f'{item}: hold the item', False); continue
            r = res(f'interact {x} {Y} {z} south --sneak'); wait(5)
            b = res(f'block {x} {Y} {z}')
            check(f'{item}: {prev} -> ironfurnaces:{to}_furnace', b.get('block') == f'ironfurnaces:{to}_furnace', (r, b))
            prev = b.get('block')
            res('close')
            if start != 'minecraft:furnace':
                print('after', item, slots(x, Y, z)[:8])
        if start != 'minecraft:furnace':
            sl = slots(x, Y, z)
            check(f'upgrading keeps the contents and augments ({start} -> {prev})',
                  cnt(sl, 0) == 7 and (sl[4] or {}).get('item') == 'ironfurnaces:augment_speed', sl[:6])
    # ItemUpgrade.useOn copies the inventory but not currentAugment: with a blue augment fitted, the new furnace's
    # first tick sees an augment change and drops its contents (the augments stay in their slots).
    x = 8
    cmd(f'setblock {x} {Y} {z} ironfurnaces:iron_furnace[facing=south]', True); wait(3)
    put(x, Y, z, 5, 'ironfurnaces:augment_factory'); wait(5)
    put(x, Y, z, 7, 'minecraft:cobblestone', 5); wait(3)
    print('blue before', slots(x, Y, z)[:9])
    res(f'tp {x + 0.5} {Y} {z + 2.5}'); wait(5); res(f'look-at-block {x} {Y} {z} south')
    hold('ironfurnaces:upgrade_gold')
    res(f'interact {x} {Y} {z} south --sneak'); wait(10)
    sl = slots(x, Y, z); ents = res('entities 8 item')
    dropped = [iname(e) for e in ents.get('entities', [])]
    print('blue after', sl[:9], dropped)
    check('upgrading with a blue augment fitted drops the contents and keeps the augment (as Java: currentAugment not copied)',
          res(f'block {x} {Y} {z}').get('block') == 'ironfurnaces:gold_furnace' and cnt(sl, 7) == 0
          and (sl[5] or {}).get('item') == 'ironfurnaces:augment_factory' and 'minecraft:cobblestone' in dropped, (sl[:9], dropped))
    cmd('kill @e[type=item]', True)
    x = 0
    cmd(f'setblock {x} {Y} {z} minecraft:furnace[facing=south]', True); wait(3)
    put(x, Y, z, 0, 'minecraft:cobblestone', 5)
    res(f'tp {x + 0.5} {Y} {z + 2.5}'); wait(5); res(f'look-at-block {x} {Y} {z} south')
    hold('ironfurnaces:upgrade_iron')
    res(f'interact {x} {Y} {z} south --sneak'); wait(10)
    ents = json.dumps(res('entities 8 item'))
    check('upgrading a vanilla furnace drops its items and makes an Iron Furnace', 'cobblestone' in ents and res(f'block {x} {Y} {z}').get('block') == 'ironfurnaces:iron_furnace', ents[:300])

def jovial():
    x, z = 4, -22
    cmd(f'setblock {x} {Y} {z} ironfurnaces:iron_furnace[facing=south]', True)
    res(f'tp {x + 0.5} {Y} {z + 2.5}'); wait(5); res(f'look-at-block {x} {Y} {z} south')
    def state():
        wait(30)
        return res(f'block {x} {Y} {z}')['state']
    def empty_hand():
        cmd('clear @s', True); wait(2); res('select 1')
    hold('ironfurnaces:item_xmas')
    res(f'interact {x} {Y} {z} south'); res('close'); s1 = state()
    shot('jovial-xmas')
    res(f'interact {x} {Y} {z} south --sneak'); sc = res('screen'); res('close'); s1b = state()
    empty_hand()
    res(f'interact {x} {Y} {z} south --sneak'); res('close'); s2 = state()
    hold('ironfurnaces:item_spooky')
    res(f'interact {x} {Y} {z} south'); res('close'); s3 = state()
    shot('jovial-spooky')
    empty_hand()
    res(f'interact {x} {Y} {z} south --sneak'); res('close'); s4 = state()
    print('jovial states', s1, s1b, s2, s3, s4, 'sneak with papers screen', json.dumps(sc)[:200])
    check(f'Wrapping Papers wrap a furnace (jovial 2, Java ItemXmas) ({s1})', 'jovial=2' in s1)
    check(f'sneaking with the papers in hand does not unwrap (Java opens the screen instead) ({s1b})', 'jovial=2' in s1b)
    check(f'sneaking with an empty hand unwraps it ({s2})', 'jovial=0' in s2)
    check(f'Spooka-lator spookalizes a furnace (jovial 1) ({s3})', 'jovial=1' in s3)
    check(f'sneaking with an empty hand cleanses it ({s4})', 'jovial=0' in s4)

def rainbow():
    x, z = 20, 10
    cmd(f'setblock {x} {Y} {z} ironfurnaces:million_furnace[facing=south]', True)
    res(f'tp {x + 0.5} {Y} {z + 8.5}'); wait(10)
    cmd(f'summon minecraft:tnt {x + 1} {Y} {z} {{fuse:1}}')
    wait(40)
    ents = res('entities 16 item')
    js = json.dumps(ents)
    print('blast entities', js[:600])
    items = [iname(e) for e in ents.get('entities', [])]
    print('blast items', items)
    check(f'a blast turns the Rainbow Furnace into one Rainbow Coal, not the furnace or its core ({items})',
          'ironfurnaces:rainbow_coal' in items and 'ironfurnaces:million_furnace' not in items and 'ironfurnaces:rainbow_core' not in items
          and res(f'block {x} {Y} {z}').get('block') != 'ironfurnaces:million_furnace')
    x, z = 24, 10
    cmd(f'setblock {x} {Y} {z} ironfurnaces:iron_furnace[facing=south]', True); wait(3)
    put(x, Y, z, 0, 'minecraft:raw_iron', 16); put(x, Y, z, 1, 'ironfurnaces:rainbow_coal', 1)
    wait(400)
    sl = slots(x, Y, z)
    print('rainbow coal', sl[:3], nbt(x, Y, z)[:300])
    check('Rainbow Coal smelts and stays in the fuel slot (a use worn off)', (sl[1] or {}).get('item') == 'ironfurnaces:rainbow_coal' and cnt(sl, 2) > 0, sl[:3])

TAGS = {'c:dusts/redstone': 'minecraft:redstone', 'c:stones': 'minecraft:stone', 'c:ingots/copper': 'minecraft:copper_ingot',
        'c:ingots/iron': 'minecraft:iron_ingot', 'c:ingots/gold': 'minecraft:gold_ingot', 'c:storage_blocks/gold': 'minecraft:gold_block',
        'c:gems/diamond': 'minecraft:diamond', 'c:gems/emerald': 'minecraft:emerald', 'c:glass_blocks/colorless': 'minecraft:glass',
        'c:obsidians': 'minecraft:obsidian', 'c:rods/blaze': 'minecraft:blaze_rod', 'minecraft:soul_fire_base_blocks': 'minecraft:soul_sand',
        'minecraft:stone_tool_materials': 'minecraft:cobblestone', 'c:storage_blocks/redstone': 'minecraft:redstone_block',
        'c:ingots/netherite': 'minecraft:netherite_ingot'}
def resolve(v):
    if isinstance(v, list):
        v = v[0]
    if isinstance(v, dict):
        v = v.get('item') or ('#' + v['tag'])
    if v.startswith('#'):
        t = v[1:]
        if t.startswith('c:furnaces/'):
            return 'ironfurnaces:' + t.split('/')[1] + '_furnace'
        return TAGS.get(t)
    return v
def crafting():
    cx, cz = 10, 0
    files = sorted(glob.glob(DATA + '/**/*.json', recursive=True))
    res(f'tp {cx + 0.5} {Y} {cz + 3.5}'); wait(5)
    for f in files:
        r = json.load(open(f, encoding='utf-8-sig'))
        if r.get('type') not in ('minecraft:crafting_shaped', 'minecraft:crafting_shapeless'):
            continue
        name = os.path.relpath(f, DATA).replace('\\', '/')
        conditioned = 'neoforge:conditions' in r
        grid = [None] * 9
        if r['type'] == 'minecraft:crafting_shaped':
            for i, row in enumerate(r['pattern']):
                for j, ch in enumerate(row):
                    if ch != ' ':
                        grid[i * 3 + j] = resolve(r['key'][ch])
        else:
            for i, v in enumerate(r['ingredients']):
                grid[i] = resolve(v)
        if any(g is None for g in grid if g is not False) and None in [resolve(v) for v in (r.get('key', {}).values() or r.get('ingredients', []))]:
            print('skip (unresolved tag)', name); continue
        cmd(f'setblock {cx} {Y} {cz} air', True); cmd(f'setblock {cx+1} {Y} {cz} air', True)
        cmd(f'setblock {cx} {Y} {cz-1} air', True)
        cmd(f'setblock {cx} {Y} {cz} minecraft:crafter[orientation=north_up]', True)
        cmd(f'setblock {cx} {Y} {cz-1} minecraft:chest[facing=south]', True)
        wait(2)
        for i, g in enumerate(grid):
            if g:
                put(cx, Y, cz, i, g, 1)
        cmd(f'setblock {cx+1} {Y} {cz} minecraft:redstone_block', True)
        wait(10)
        sl = [s for s in slots(cx, Y, cz - 1) if s]
        want = r['result']['id']; n = r['result'].get('count', 1)
        got = sl[0] if sl else None
        if conditioned:
            tag = r["neoforge:conditions"][0]["value"].get("tag", "")
            if tag in TAGS:
                check(f'recipe {name}: loaded, its tag {tag} has items (NeoForge and 26.3 both have it), crafts {n} {want}', got and got['item'] == want and got['count'] == n, (grid, got))
            else:
                check(f'recipe {name}: not loaded, its tag {tag} is empty without a mod that adds it, as in Java', got is None, got)
        else:
            check(f'recipe {name} crafts {n} {want}', got and got['item'] == want and got['count'] == n, (grid, got))
    cmd(f'setblock {cx+1} {Y} {cz} air', True)

def creative_tab():
    # The mod tabs are on page 2 of the creative tabs (1 / 2): page over, then try each tab spot of both rows.
    res('close'); cmd('gamemode creative', True); cmd('clear @s', True); wait(5)
    res('key e tap'); wait(15)
    print('creative page', res('click-button >')); wait(5)
    found = None
    spots = [(x, 235) for x in (475, 502, 529, 555, 582, 616, 643)] + [(x, 394) for x in (475, 502, 529, 555, 582, 616, 643)]
    for i, (x, y) in enumerate(spots):
        res(f'click-at {x} {y}'); wait(6)
        ui = json.dumps(res('ui')) + json.dumps(res('screen'))
        if 'ironfurnaces:iron_furnace' in ui:  # inventory empty; GuideME's guide items carry an ironfurnaces id, so look for a furnace
            found = (x, y)
            print('iron furnaces tab at', found, ui[:1500])
            shot('creative-tab')
            break
    if not found:
        shot('creative-tab-not-found')
    check('creative inventory has the Iron Furnaces tab (page 2) and it lists the furnaces', found is not None, found)
    res('close')

def command():
    r = call('command ironfurnaces'); wait(20)
    sc = res('screen')
    print('command', r, json.dumps(sc)[:300])
    shot('commands-menu')
    check('/ironfurnaces opens the commands menu (GuideME)', sc.get('screen') not in (None, 'playing'), sc)
    res('close'); wait(5)

def loot_hoppers():
    x, z = 0, 12
    cmd(f'setblock {x} {Y+1} {z} ironfurnaces:iron_furnace[facing=south]', True)
    cmd(f'setblock {x} {Y+2} {z} minecraft:hopper[facing=down]', True)
    cmd(f'setblock {x} {Y} {z} minecraft:hopper[facing=down]', True)
    cmd(f'setblock {x} {Y-1} {z} minecraft:chest', True)
    wait(3)
    put(x, Y + 1, z, 1, 'minecraft:coal_block', 4)
    put(x, Y + 2, z, 0, 'minecraft:raw_iron', 4)
    wait(900)
    chest = [s for s in slots(x, Y - 1, z) if s]
    fur = slots(x, Y + 1, z)
    print('hoppers chest', chest, 'furnace', fur[:3])
    check('a hopper on top feeds the input and one below takes the results into a chest', any(s['item'] == 'minecraft:iron_ingot' for s in chest), chest)
    x = 4
    cmd(f'setblock {x} {Y} {z} ironfurnaces:gold_furnace[facing=south]', True); wait(3)
    put(x, Y, z, 0, 'minecraft:raw_iron', 3)
    res(f'tp {x + 0.5} {Y} {z + 3.5}'); wait(5)
    cmd(f'setblock {x} {Y} {z} air destroy'); wait(20)
    ents = res('entities 8 item'); print('break entities', json.dumps(ents)[:600])
    items = [(iname(e), icount(e)) for e in ents.get('entities', [])]
    print('broken gold furnace drops', items)
    check('a broken furnace drops itself and its contents (loot table)', ('ironfurnaces:gold_furnace', 1) in items and any(i == 'minecraft:raw_iron' for i, c in items), items)


def advancement_and_names():
    r = call('command advancement grant @s only ironfurnaces:coal')
    print('advancement', r)
    check('ironfurnaces:coal is not loaded, as in Java 4.4.2 (its file is under advancements/, a folder 26.x does not read)',
          any('Unknown advancement' in c for c in r.get('chat', [])), r)
    names = {}
    for item in ('ironfurnaces:iron_furnace', 'ironfurnaces:item_xmas', 'ironfurnaces:item_copy', 'ironfurnaces:augment_fuel',
                 'ironfurnaces:upgrade_obsidian2', 'ironfurnaces:million_furnace', 'ironfurnaces:item_heater'):
        r = call(f'command give @s {item}')
        names[item] = ' '.join(r.get('chat', []))
    print('names', names)
    check('items show the Java en_us names', 'Furnace Wrapping Papers' in names['ironfurnaces:item_xmas'] and 'Furnace Settings Linker' in names['ironfurnaces:item_copy']
          and 'Rainbow Furnace' in names['ironfurnaces:million_furnace'] and 'Crystal to Obsidian Furnace Upgrade' in names['ironfurnaces:upgrade_obsidian2'], names)

def tooltips():
    cmd('gamemode survival'); cmd('clear @s')
    items = ['ironfurnaces:iron_furnace', 'ironfurnaces:million_furnace', 'ironfurnaces:augment_speed', 'ironfurnaces:augment_factory',
             'ironfurnaces:item_heater', 'ironfurnaces:item_copy', 'ironfurnaces:item_xmas', 'ironfurnaces:item_spooky', 'ironfurnaces:upgrade_gold']
    for it in items:
        cmd(f'give @s {it}', True)
    wait(10)
    res('open-inventory'); wait(10)
    sc = res('screen')
    print('inventory screen', json.dumps(sc)[:1500])
    for i, it in enumerate(items):
        x = 488 + 18 * i; y = 382  # GUI 1120x630 at scale 2: inventory at 472,232, hotbar row y 374
        for slot in sc.get('slots', []):
            if isinstance(slot, dict) and slot.get('item') == it and 'x' in slot:
                x, y = slot['x'] + 8, slot['y'] + 8
        res(f'scroll-at {x} {y} 0'); wait(4)
        shot('tooltip-' + it.split(':')[1])
    res('close'); cmd('gamemode creative')

ALL = (advancement_and_names, tooltips, tiers, augments, generators, factory_energy, upgrades, jovial, rainbow, crafting, creative_tab, command, loot_hoppers)
ONLY = os.environ.get('IF_ONLY')
for fn in ALL:
    if not ONLY or fn.__name__ in ONLY.split(','):
        section(fn)
print('log tail', json.dumps(res('logs --lines 5'))[:400])
finish()
