"""The W guide's index for Storage Drawers, in the form the kit reads (as Elevator's and Iron Furnaces'): pages written
with a small front matter (`navigation: title:`, `parent:`, `position:`, `icon:` and `item_ids:`) and an index.json of
item -> page, titles (also `titles_<locale>` from the `_<locale>` folders), parents, positions, icons and requires.

Run:  python tools/guide_index.py   (rewrites assets/storagedrawers/ae2guide/index.json, checks every block/item id)."""
import json
import os
import re

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..')
NS = 'storagedrawers'
GUIDE = os.path.join(ROOT, 'assets', NS, 'ae2guide')


def front_matter(text):
    """(title, parent, position, icon, item ids, required items, the page without its front matter)."""
    if not text.startswith('---\n'):
        return None, None, None, None, [], [], text
    head, body = text[4:].split('\n---\n', 1)
    meta, lists, in_list = {}, {'item_ids': [], 'requires': []}, None
    for line in head.splitlines():
        s = line.strip()
        if s.endswith(':') and s[:-1] in lists:
            in_list = s[:-1]
            continue
        if in_list and s.startswith('- '):
            lists[in_list].append(s[2:].strip())
            continue
        in_list = None
        m = re.match(r'(title|parent|position|icon):\s*(.*)$', s)
        if m:
            meta[m.group(1)] = m.group(2).strip()
    return (meta.get('title'), meta.get('parent'), meta.get('position'), meta.get('icon'),
            lists['item_ids'], lists['requires'], body.lstrip('\n'))


def pages_in(folder):
    out = {}
    for dirpath, _, files in os.walk(folder):
        for f in files:
            if f.endswith('.md'):
                path = os.path.join(dirpath, f)
                out[os.path.relpath(path, folder).replace(os.sep, '/')] = open(path, encoding='utf-8').read()
    return out


def build():
    root_pages = {n: t for n, t in pages_in(GUIDE).items() if not n.startswith('_')}
    names = sorted(root_pages, key=lambda n: (n != 'index.md', int(front_matter(root_pages[n])[2] or 0), n))
    index = {'items': {}, 'titles': {}, 'parents': {}, 'positions': {}, 'icons': {}, 'categories': [], 'requires': {}}
    for name in names:
        title, parent, position, icon, items, requires, _ = front_matter(root_pages[name])
        index['titles'][name] = title or name.removesuffix('.md')
        index['positions'][name] = str(position or 0)
        if parent:
            index['parents'][name] = parent
        if requires:
            index['requires'][name] = requires
        for item in items:
            index['items'].setdefault(item, name)
        icon = icon if icon and ':' in icon else (f'{NS}:{icon}' if icon else (items[0] if items else None))
        if icon:
            index['icons'][name] = icon
    for folder in sorted(os.listdir(GUIDE)):
        if folder.startswith('_') and os.path.isdir(os.path.join(GUIDE, folder)):
            loc = folder[1:]
            titles = {}
            for name, text in pages_in(os.path.join(GUIDE, folder)).items():
                title = front_matter(text)[0]
                if title:
                    titles[name] = title
            index[f'titles_{loc}'] = titles
    return index


def check(index):
    missing = []
    for kind in ('block', 'item'):
        d = os.path.join(ROOT, 'data', NS, 'sunrise', kind)
        for f in sorted(os.listdir(d)):
            ident = f'{NS}:{f.removesuffix(".json")}'
            if ident not in index['items']:
                missing.append(ident)
    return missing


if __name__ == '__main__':
    idx = build()
    with open(os.path.join(GUIDE, 'index.json'), 'w', encoding='utf-8', newline='\n') as fh:
        json.dump(idx, fh, indent=2, ensure_ascii=False)
    print(len(idx['items']), 'items,', len(idx['titles']), 'pages')
    print('not covered:', check(idx) or 'none')
