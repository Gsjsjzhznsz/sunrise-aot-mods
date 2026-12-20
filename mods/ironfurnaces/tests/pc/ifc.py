"""Control helpers for Iron Furnaces PC tests: sunrise-ctl.exe --api, one line per call."""
import json, os, subprocess, time, re
CTL = os.environ['IF_CTL']; SOCK = os.environ['IF_SOCK']; OUT = os.environ['IF_OUT'].replace(chr(92), '/')
results = []
def call(line, timeout=120):
    head, _, rest = line.partition(' ')
    args = [head] + ([rest] if head == 'command' else rest.split()) if rest else [head]
    p = subprocess.run([CTL, '--socket', SOCK, '--timeout', str(timeout)] + args, capture_output=True, text=True,
                       timeout=timeout + 30)
    txt = p.stdout.strip()
    try:
        return json.loads(txt.splitlines()[-1]) if txt else {'error': p.stderr.strip()}
    except Exception:
        return {'raw': txt, 'stderr': p.stderr.strip()}
def res(line, **kw):
    r = call(line, **kw)
    return r.get('result', r) if isinstance(r, dict) else r
def cmd(c, quiet=False):
    r = call('command ' + c)
    if not quiet:
        print('>', c, '->', json.dumps(r)[:240], flush=True)
    return r
def wait(ticks):
    return res(f'wait {ticks}', timeout=max(120, ticks // 5))
def check(name, ok, detail=''):
    results.append((name, bool(ok)))
    print(('PASS ' if ok else 'FAIL ') + name + (': ' + str(detail)[:500] if detail != '' else ''), flush=True)
    return ok
def shot(name):
    p = f'{OUT}/shots/{name}.png'
    r = res('screenshot ' + p)
    print('shot', p, r, flush=True)
    return p
def ticks():
    return res('status').get('ticks')
def finish():
    bad = [n for n, ok in results if not ok]
    print(f'pass {len(results) - len(bad)} fail {len(bad)}', flush=True)
    for n in bad:
        print('  failed:', n)
