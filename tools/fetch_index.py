#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""抓取两个模组站的数据后端，落盘 sites.json。

- playsunrise.net：数据后端是 sunrise-org.github.io/sunrise-mods/v2/index.json
  （schema 2：projects[]，每个项目带 repository {name, path} —— GitHub 源仓库）。
- playhorizon.dev：无公开 JSON 后端；抓 /mods 列表页拿全部 slug，
  再逐个抓 /mods/<slug> 详情页，从 HTML 里提取
  dl.playhorizon.dev/mods/releases/<slug>-<ver>/<slug>-<ver>.hmod|.zip 下载地址。

输出 sites.json 结构：
{
  "generated": "<iso>",
  "sunrise": {"source": "...", "projects": [...]},
  "horizon": {"source": "...", "projects": [...]}
}
"""
from __future__ import annotations
import concurrent.futures as cf
import json
import os
import re
import sys
import urllib.request
from datetime import datetime, timezone

SUNRISE_INDEX = "https://sunrise-org.github.io/sunrise-mods/v2/index.json"
HORIZON_LIST = "https://playhorizon.dev/mods"
HORIZON_DETAIL = "https://playhorizon.dev/mods/{slug}"
OUT = os.path.join(os.path.dirname(__file__), "..", "sites.json")

UA = {"User-Agent": "sunrise-aot-mods/1.0 (mod registry fetcher)"}


def get(url: str, timeout: int = 30) -> bytes:
    req = urllib.request.Request(url, headers=UA)
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return r.read()


def fetch_sunrise() -> dict:
    raw = json.loads(get(SUNRISE_INDEX))
    projects = []
    for p in raw.get("projects", []):
        repo = p.get("repository") or {}
        projects.append({
            "id": p.get("slug") or p.get("mod"),
            "slug": p.get("slug"),
            "mod_id": p.get("mod"),
            "kind": p.get("kind"),
            "name": p.get("name"),
            "summary": (p.get("summary") or "")[:300],
            "repository": repo.get("name"),
            "repo_path": repo.get("path", "."),
            "downloads": p.get("downloads"),
        })
    return {
        "source": SUNRISE_INDEX,
        "serial": raw.get("serial"),
        "generated_at_site": raw.get("generated"),
        "count": len(projects),
        "projects": projects,
    }


def horizon_slugs(html: str) -> list[str]:
    slugs = sorted(set(re.findall(r'href="/mods/([\w-]+)"', html)))
    return slugs


def parse_detail(html: str, slug: str) -> dict | None:
    # 详情页里能拿到的字段：下载地址（.hmod/.zip）、版本（文件名里）、类型
    urls = re.findall(
        r'https://dl\.playhorizon\.dev/mods/releases/([\w.\-]+)/([\w.\-]+\.(?:hmod|zip))', html)
    if not urls:
        return None
    path, file = urls[0]
    m = re.search(re.escape(slug) + r'-([\w.\-]+)\.(hmod|zip)', file)
    version = m.group(1) if m else ""
    kind = "native" if file.endswith(".hmod") else "assets"
    return {"slug": slug, "version": version, "kind": kind,
            "download": f"https://dl.playhorizon.dev/mods/releases/{path}/{file}"}


def fetch_horizon(refresh: bool, known: dict[str, dict]) -> dict:
    html = get(HORIZON_LIST).decode("utf-8", "replace")
    slugs = horizon_slugs(html)
    todo = [s for s in slugs if refresh or s not in known]
    projects = {s: known[s] for s in slugs if s in known}

    def one(slug: str):
        try:
            return slug, parse_detail(get(HORIZON_DETAIL.format(slug=slug)).decode("utf-8", "replace"), slug)
        except Exception as e:  # 网络抖动不阻塞整体
            return slug, {"slug": slug, "error": str(e)[:120]}

    with cf.ThreadPoolExecutor(max_workers=16) as ex:
        for slug, info in ex.map(one, todo):
            if info:
                projects[slug] = info
    return {
        "source": HORIZON_LIST,
        "listed": len(slugs),
        "resolved": sum(1 for v in projects.values() if v.get("download")),
        "projects": [projects.get(s, {"slug": s, "error": "unresolved"}) for s in slugs],
    }


def main() -> int:
    refresh = "--refresh" in sys.argv
    out_path = os.path.abspath(OUT)
    known: dict[str, dict] = {}
    if os.path.exists(out_path) and not refresh:
        try:
            prev = json.load(open(out_path, encoding="utf-8"))
            known = {p["slug"]: p for p in prev.get("horizon", {}).get("projects", []) if p.get("download")}
        except Exception:
            pass
    sunrise = fetch_sunrise()
    horizon = fetch_horizon(refresh, known)
    doc = {
        "generated": datetime.now(timezone.utc).isoformat(),
        "sunrise": sunrise,
        "horizon": horizon,
    }
    json.dump(doc, open(out_path, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    print(f"[fetch_index] sunrise {sunrise['count']} 项目 | horizon 列表 {horizon['listed']} / 解析 {horizon['resolved']} → {out_path}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
