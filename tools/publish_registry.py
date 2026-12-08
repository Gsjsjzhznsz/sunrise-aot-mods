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

import json
import os
import sys
import tomllib
import urllib.request
from datetime import datetime, timezone

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
SITES = os.path.join(ROOT, "sites.json")
STATUS = os.path.join(ROOT, "status.json")
MANIFEST = os.path.join(ROOT, "bundle", "mods-manifest.json")
BUNDLE_MODS = os.path.join(ROOT, "bundle", "mods")
MODS_SRC = os.path.join(ROOT, "mods")
OUT = os.path.join(ROOT, "registry", "index.json")
UA = {"User-Agent": "sunrise-aot-mods/1.0 (registry publisher)"}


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
