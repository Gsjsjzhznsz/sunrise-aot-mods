#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""生成商店注册表 registry/index.json（market.js 的 v2 schema）。

三个来源合并：
- bundle/mods-manifest.json + status.json：AOT 编译通过的模组 → delivery="builtin"
  （代码已编进引擎 wasm，商店"安装"= 写启用列表，无下载）。
- status.json 里 build-failed / fetched 的准入模组 → kind="native-mod" 待适配，
  商店可见但不可装（诚实标注）。
- sites.json sunrise 里 kind="mod" 的上游内容模组 → 数据包，直接下载安装
  （releases 沿用上游注册表的 url+sha256+size，镜像通道负责 CORS）。

用法: publish_registry.py [--out registry/index.json] [--upstream-live]
"""
from __future__ import annotations

import hashlib
import json
import mimetypes
import os
import re
import sys
import time
import tomllib
import urllib.parse
import urllib.request
from datetime import datetime, timezone

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
SITES = os.path.join(ROOT, "sites.json")
STATUS = os.path.join(ROOT, "status.json")
MANIFEST = os.path.join(ROOT, "bundle", "mods-manifest.json")
BUNDLE_MODS = os.path.join(ROOT, "bundle", "mods")
MODS_SRC = os.path.join(ROOT, "mods")
OUT = os.path.join(ROOT, "registry", "index.json")
ICONS_DIR = os.path.join(ROOT, "registry", "icons")
ICON_CACHE = os.path.join(ROOT, "registry", "modrinth-icon-cache.json")
UA = {"User-Agent": "sunrise-aot-mods/1.0 (registry publisher)"}
MODRINTH = "https://api.modrinth.com/v2"


def load_json(path: str, default):
    if os.path.exists(path):
        with open(path, encoding="utf-8") as f:
            return json.load(f)
    return default


def read_toml_info(mod_dir: str) -> dict:
    """读模组清单（sunrise-mod.toml 优先），取 id/name/version/description/authors。"""
    for name in ("sunrise-mod.toml", "horizon-mod.toml"):
        p = os.path.join(mod_dir, name)
        if os.path.exists(p):
            try:
                with open(p, "rb") as f:
                    t = tomllib.load(f)
                return {
                    "id": str(t.get("id", "")),
                    "name": str(t.get("name", "")),
                    "version": str(t.get("version", "")),
                    "description": str(t.get("description", "")),
                    "authors": [str(a) for a in (t.get("authors") or [])],
                    "homepage": str(t.get("homepage", "") or t.get("issues", "") or ""),
                }
            except Exception as e:  # 清单坏了也要出索引
                return {"error": f"{name}: {e}"}
    return {}


def upstream_content_releases() -> dict:
    """拉上游 sunrise 注册表，取内容模组（kind=mod）的 releases（url/sha256/size 原样沿用）。"""
    url = "https://sunrise-org.github.io/sunrise-mods/v2/index.json"
    out = {}
    try:
        req = urllib.request.Request(url, headers=UA)
        with urllib.request.urlopen(req, timeout=30) as r:
            idx = json.load(r)
        base = url.rsplit("/", 1)[0] + "/"
        for p in idx.get("projects", []):
            if str(p.get("kind", "mod")) != "mod":
                continue
            rels = []
            for rel in p.get("releases", []):
                f = rel.get("file") or {}
                rels.append({
                    "version": str(rel.get("version", "")),
                    "published": str(rel.get("published", "")),
                    "file": {
                        "url": str(f.get("url", "")),
                        "sha256": str(f.get("sha256", "")),
                        "size": int(f.get("size", 0) or 0),
                    },
                })
            if rels:
                out[str(p.get("slug") or p.get("mod") or p.get("id") or "")] = rels
    except Exception as e:
        print(f"warn: 上游注册表拉取失败（内容模组将无版本）: {e}", file=sys.stderr)
    return out


def upstream_icons() -> dict:
    """拉上游 sunrise 注册表，取 slug → 绝对图标 URL（全部 149 个都有 icon）。"""
    url = "https://sunrise-org.github.io/sunrise-mods/v2/index.json"
    out = {}
    try:
        req = urllib.request.Request(url, headers=UA)
        with urllib.request.urlopen(req, timeout=30) as r:
            idx = json.load(r)
        base = url.rsplit("/", 1)[0] + "/"
        for p in idx.get("projects", []):
            slug = str(p.get("slug") or p.get("mod") or p.get("id") or "")
            icon = str(p.get("icon") or "")
            if slug and icon:
                out[slug] = icon if icon.startswith("http") else base + icon
    except Exception as e:
        print(f"warn: 上游图标拉取失败（这批将用 Modrinth/占位兜底）: {e}", file=sys.stderr)
    return out


def _norm(s: str) -> str:
    return re.sub(r"[^a-z0-9]+", "", str(s).lower())


def modrinth_icon(slug: str, name: str, cache: dict) -> str:
    """Modrinth 搜索取图标：只在 slug/title 规范化后精确命中时才采用（宁缺勿错）。
    结果写入缓存，重跑零请求。返回绝对 URL 或空串。"""
    for key in (slug, name):
        nk = _norm(key)
        if nk and nk in cache:
            return str(cache[nk] or "")
    result = ""
    for q in dict.fromkeys([name, slug]):
        if not q:
            continue
        try:
            u = f"{MODRINTH}/search?limit=5&query={urllib.parse.quote(q)}"
            req = urllib.request.Request(u, headers=UA)
            with urllib.request.urlopen(req, timeout=15) as r:
                hits = (json.load(r) or {}).get("hits") or []
            nq = _norm(q)
            for h in hits:
                if _norm(h.get("slug", "")) == nq or _norm(h.get("title", "")) == nq:
                    result = str(h.get("icon_url") or "")
                    break
            if result:
                break
        except Exception:
            pass
        time.sleep(0.22)  # Modrinth 300 req/min 限流
    for key in (slug, name):
        nk = _norm(key)
        if nk:
            cache[nk] = result
    return result


def placeholder_svg(slug: str, name: str) -> str:
    """确定性配色 + 首字母的占位图标（无网络也能给每个模组一个可辨识图形）。"""
    h = hashlib.md5(slug.encode("utf-8")).digest()
    hue = h[0] / 255 * 360
    hue2 = (hue + 40 + h[1] % 60) % 360
    words = [w for w in re.split(r"[^A-Za-z0-9]+", str(name)) if w]
    initials = (words[0][0] + (words[1][0] if len(words) > 1 else "")).upper()[:2] or "M"
    svg = ("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 64 64'>"
           f"<defs><linearGradient id='g' x1='0' y1='0' x2='1' y2='1'>"
           f"<stop offset='0' stop-color='hsl({hue:.0f},55%,52%)'/>"
           f"<stop offset='1' stop-color='hsl({hue2:.0f},60%,38%)'/>"
           "</linearGradient></defs>"
           "<rect width='64' height='64' rx='12' fill='url(#g)'/>"
           f"<text x='32' y='41' font-family='sans-serif' font-size='26' font-weight='600' "
           "fill='rgba(255,255,255,.92)' text-anchor='middle'>" + initials + "</text></svg>")
    return svg


def ext_for(url: str, head: bytes) -> str:
    m = re.search(r"\.(png|jpe?g|webp|gif|svg|bmp|ico)(?:[?#]|$)", url, re.I)
    if m:
        e = m.group(1).lower()
        return ".jpg" if e == "jpeg" else "." + e
    kind = mimetypes.guess_type("x" + (".png" if head[:4] == b"\x89PNG" else ""))[0]
    if head[:4] == b"\x89PNG":
        return ".png"
    if head[:3] == b"\xff\xd8\xff":
        return ".jpg"
    if head[:5].lstrip() == b"<svg" or head[:4].lstrip() == b"<?xm":
        return ".svg"
    if head[:3] == b"GIF":
        return ".gif"
    return ".png"


def ensure_icons(projects: list[dict], do_icons: bool) -> None:
    """给每个 project 落一个本地图标 registry/icons/<slug>.<ext>，p["icon"]="icons/…"。
    优先级：本地模组目录图标 → 上游图标 → Modrinth 匹配 → SVG 占位。
    相对路径对同源 gh-pages 与 raw/jsdelivr 兑底源都成立（market.js 会拼 base）。"""
    os.makedirs(ICONS_DIR, exist_ok=True)
    cache = {}
    if os.path.exists(ICON_CACHE):
        try:
            cache = json.load(open(ICON_CACHE, encoding="utf-8"))
        except Exception:
            cache = {}
    up_icons = upstream_icons() if do_icons else {}
    net_hits = placeholder_n = 0
    for p in projects:
        slug = str(p.get("slug") or "")
        if not slug or p.get("icon"):
            continue
        name = str(p.get("name") or slug)
        path = None
        # 1) 本地模组目录自带 icon（villagefolk/icon.svg 等）
        for d in (os.path.join(MODS_SRC, slug), os.path.join(BUNDLE_MODS, slug)):
            if not os.path.isdir(d):
                continue
            for fn in sorted(os.listdir(d)):
                low = fn.lower()
                if low in ("icon.svg", "icon.png", "icon.jpg", "icon.jpeg", "icon.webp"):
                    src = os.path.join(d, fn)
                    e = os.path.splitext(fn)[1].lower()
                    dst = os.path.join(ICONS_DIR, slug + e)
                    if not os.path.exists(dst):
                        with open(src, "rb") as fr, open(dst, "wb") as fw:
                            fw.write(fr.read())
                    path = "icons/" + slug + e
                    break
            if path:
                break
        # 2) 上游图标
        if path is None and do_icons and slug in up_icons:
            url = up_icons[slug]
            try:
                req = urllib.request.Request(url, headers=UA)
                with urllib.request.urlopen(req, timeout=20) as r:
                    data = r.read()
                if data:
                    e = ext_for(url, data[:8])
                    with open(os.path.join(ICONS_DIR, slug + e), "wb") as f:
                        f.write(data)
                    path = "icons/" + slug + e
            except Exception:
                pass
        # 3) Modrinth 匹配（仅 horizon 来源：sunrise 来源已在上游覆盖）
        if path is None and do_icons and str(p.get("site") or "") == "horizon":
            url = modrinth_icon(slug, name, cache)
            if url:
                try:
                    req = urllib.request.Request(url, headers=UA)
                    with urllib.request.urlopen(req, timeout=20) as r:
                        data = r.read()
                    if data:
                        e = ext_for(url, data[:8])
                        with open(os.path.join(ICONS_DIR, slug + e), "wb") as f:
                            f.write(data)
                        path = "icons/" + slug + e
                        net_hits += 1
                except Exception:
                    pass
        # 4) SVG 占位兜底（保证 412 条全部有图）
        if path is None:
            with open(os.path.join(ICONS_DIR, slug + ".svg"), "w", encoding="utf-8") as f:
                f.write(placeholder_svg(slug, name))
            path = "icons/" + slug + ".svg"
            placeholder_n += 1
        p["icon"] = path
    if do_icons:
        with open(ICON_CACHE, "w", encoding="utf-8") as f:
            json.dump(cache, f, ensure_ascii=False, indent=0)
    print(f"icons: modrinth 命中 {net_hits}，占位 {placeholder_n}，共 {len(projects)} 条")


def main() -> None:
    sites = load_json(SITES, {})
    status = load_json(STATUS, {"mods": {}})
    man = load_json(MANIFEST, {"aot": []})
    live = "--upstream-live" in sys.argv
    upstream = upstream_content_releases() if live else load_json(
        os.path.join(ROOT, "registry", "upstream-content.json"), {})

    st = status.get("mods", {})
    aot_ids = {a["id"] for a in man.get("aot", [])} | {a["dir"] for a in man.get("aot", [])}
    projects: list[dict] = []

    # 1) AOT built-ok：builtin 交付。安装=写启用列表（market.js installEntry 分支）。
    #    status.json 的键与 mods.json 的 id 一致（armor-hud），bundle 清单的 id 是
    #    模组真名（armorhud）——两边都建索引，任一对上都算命中。
    aot_by_key = {}
    for a in man.get("aot", []):
        aot_by_key[a["id"]] = a
        aot_by_key[a.get("dir") or a["id"]] = a
    for mod_id, s in st.items():
        a = aot_by_key.get(mod_id)
        if s.get("state") != "built-ok" or a is None:
            continue
        info = read_toml_info(os.path.join(BUNDLE_MODS, a.get("dir", mod_id)))
        modid = info.get("id") or a.get("id") or mod_id
        projects.append({
            "slug": mod_id,
            "mod": modid,
            "kind": "mod",
            "delivery": "builtin",
            "site": str(s.get("site", "")),
            "name": info.get("name") or mod_id,
            "authors": info.get("authors", []),
            "summary": (info.get("description") or f"{mod_id} — wasm32 AOT 编译通过。")[:280],
            "description": (info.get("description") or "") + "\n\n已 AOT 编译进引擎 wasm（内置通道）：" +
                            "安装即写启用列表，重启游戏后生效，无需下载。",
            "homepage": info.get("homepage", ""),
            "categories": ["aot-ok"],
            "downloads": 0,
            "releases": [{
                "version": str(info.get("version") or s.get("version", "")),
                "published": s.get("fetched_at", ""),
                "file": {"url": "", "sha256": str(s.get("sha256", "")), "size": int(s.get("bytes", 0) or 0)},
            }],
        })

    # 2) 准入但未编译通过：native-mod 待适配（可见、不可装）。
    for mod_id, s in st.items():
        if s.get("state") == "built-ok":
            continue
        info = read_toml_info(os.path.join(MODS_SRC, mod_id))
        projects.append({
            "slug": mod_id,
            "mod": mod_id,
            "kind": "native-mod",
            "delivery": "",
            "state": "pending",
            "site": str(s.get("site", "")),
            "name": info.get("name") or mod_id,
            "authors": info.get("authors", []),
            "summary": (info.get("description") or
                        f"{mod_id} — 源码已收录，wasm32 AOT 编译未通过，等引擎适配。")[:280],
            "description": (info.get("description") or "") +
                            "\n\n源码已收录（" + str(s.get("site", "?")) + " 站点）。" +
                            "wasm AOT 编译未通过：" + str(s.get("error", "待重试"))[:200] +
                            "。引擎适配后本条目自动转为可装。",
            "homepage": info.get("homepage", "") or str(s.get("source_url", "")),
            "categories": ["aot-pending"],
            "downloads": 0,
            "releases": [],
        })

    # 3) 上游内容模组（数据包，直接下载安装；releases 沿用上游）。
    sun_projects = sites.get("sunrise", {}).get("projects", [])
    admitted = set(st.keys())
    for p in sun_projects:
        if str(p.get("kind", "mod")) != "mod":
            continue
        slug = str(p.get("slug") or p.get("id") or "")
        if not slug or slug in aot_ids or slug in admitted:
            continue
        rels = upstream.get(slug, [])
        if not rels and not live:
            continue  # 无上游 releases 数据就不列（避免空壳条目）
        projects.append({
            "slug": slug,
            "mod": str(p.get("mod_id") or slug),
            "kind": "mod",
            "delivery": "download",
            "name": str(p.get("name") or slug),
            "authors": [],
            "summary": str(p.get("summary") or "")[:280],
            "homepage": ("https://github.com/" + p["repository"]) if p.get("repository") else "",
            "categories": ["content"],
            "downloads": int(p.get("downloads", 0) or 0),
            "releases": rels,
        })

    projects.sort(key=lambda x: (0 if x.get("delivery") == "builtin" else
                                 1 if x.get("kind") == "mod" else 2, x["slug"]))
    do_icons = "--no-icons" not in sys.argv
    try:
        ensure_icons(projects, do_icons)
    except Exception as e:
        print(f"warn: 图标管线失败（无图标继续发布）: {e}", file=sys.stderr)
    cats = [
        {"id": "aot-ok", "name": "AOT 已编译（装了就能用）"},
        {"id": "content", "name": "内容模组（数据）"},
        {"id": "aot-pending", "name": "源码收录 · 待 wasm 适配"},
    ]
    out = {
        "schema": 2,
        "generated": datetime.now(timezone.utc).isoformat(),
        "source": "Gsjsjzhznsz/sunrise-aot-mods",
        "categories": cats,
        "projects": projects,
    }
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "w", encoding="utf-8") as f:
        json.dump(out, f, ensure_ascii=False, indent=1)
    builtin = sum(1 for p in projects if p.get("delivery") == "builtin")
    pending = sum(1 for p in projects if p.get("state") == "pending")
    content = sum(1 for p in projects if p.get("delivery") == "download")
    print(f"registry published: {OUT}")
    print(f"builtin(可装)={builtin} content={content} pending(待适配)={pending} total={len(projects)}")


if __name__ == "__main__":
    main()
