#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""按 mods.json 准入清单批量抓取模组源码包，解包到 mods/<id>/，写 status.json。

来源（两站都是"源码随包"发行）：
- sunrise：GitHub 仓库 releases 里最新的 `<slug>-<version>.smod`
  （仓库从 sites.json 的 repository 字段来；.smod 是 zip，含
  sunrise-mod.toml + Cargo.toml + Cargo.lock + src/ + assets/ + page/）。
- horizon：dl.playhorizon.dev 的 `<slug>-<version>.hmod`
  （zip，含 horizon-mod.toml + Cargo.toml + src/ + assets/ + mod.wasm）。

 mods/<id>/ 只保留源码工程（去掉 page/、*.sigstore.json、mod.wasm——
 wasm 本体是 Horizon 引擎的动态加载物，对 AOT 无用）。
"""
from __future__ import annotations
import hashlib
import io
import json
import os
import re
import sys
import urllib.request
import zipfile
from datetime import datetime, timezone

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
SITES = os.path.join(ROOT, "sites.json")
ALLOW = os.path.join(ROOT, "mods.json")
STATUS = os.path.join(ROOT, "status.json")
UA = {"User-Agent": "sunrise-aot-mods/1.0 (mod registry fetcher)"}
DROP_PARTS = ("page/", "icon", "evidence/", "docs/")


def get(url: str, timeout: int = 60) -> bytes:
    req = urllib.request.Request(url, headers=UA)
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return r.read()


def gh_api(url: str) -> object:
    headers = {**UA, "Accept": "application/vnd.github+json"}
    token = os.environ.get("GITHUB_TOKEN") or os.environ.get("GH_TOKEN")
    if token:
        headers["Authorization"] = f"Bearer {token}"
    req = urllib.request.Request(url, headers=headers)
    with urllib.request.urlopen(req, timeout=30) as r:
        return json.load(r)


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def load_json(path: str, default):
    if os.path.exists(path):
        return json.load(open(path, encoding="utf-8"))
    return default


def sunrise_release(slug: str, mod_id: str, repo: str | None, repo_path: str) -> dict:
    """GitHub releases → 最新 release 的 `<slug|mod_id>-<version>.smod`。
    站点 slug（armor-hud）与模组 id（armorhud）可能不同——发行资产用模组 id。"""
    if not repo:
        return {"error": "sites.json 无 repository"}
    rels = gh_api(f"https://api.github.com/repos/{repo}/releases?per_page=100")
    if isinstance(rels, dict):
        return {"error": f"releases API: {rels.get('message', '?')}"}
    names = [slug]
    if mod_id and mod_id != slug:
        names.append(mod_id)
    pat = re.compile(rf"({'|'.join(re.escape(n) for n in names)})-[\w.\-+]+\.smod")
    for rel in rels:
        for a in rel.get("assets", []):
            if pat.fullmatch(a["name"]):
                return {"url": a["browser_download_url"], "version": rel.get("tag_name", ""),
                        "repo": repo, "repo_path": repo_path}
    return {"error": f"{repo} 无 {'/'.join(names)}-*.smod 资产"}


def horizon_release(info: dict) -> dict:
    url = info.get("download")
    if not url:
        return {"error": info.get("error") or "详情页未解析出下载地址"}
    return {"url": url, "version": info.get("version", ""), "repo": None, "repo_path": "."}


def unpack(data: bytes, dest: str) -> int:
    """解包 .smod/.hmod（zip）到 dest，剔除非源码部分；返回文件数。"""
    os.makedirs(dest, exist_ok=True)
    n = 0
    with zipfile.ZipFile(io.BytesIO(data)) as z:
        for name in z.namelist():
            if name.endswith("/"):
                continue
            if any(name.startswith(p) or ("/" + p) in ("/" + name) for p in ("page/", "evidence/", "docs/")):
                continue
            if name.endswith(".sigstore.json") or name == "mod.wasm":
                continue
            target = os.path.join(dest, name)
            os.makedirs(os.path.dirname(target), exist_ok=True)
            with open(target, "wb") as f:
                f.write(z.read(name))
            n += 1
    return n


def fetch_one(entry: dict, sunrise_by_id: dict,
              horizon_by_id: dict) -> tuple[str, dict, str | None]:
    """抓一个模组。返回 (mid, status记录或None, 错误信息或None)。纯函数（不动共享状态）。"""
    mid, site = entry["id"], entry.get("site", "sunrise")
    try:
        if site == "sunrise":
            p = sunrise_by_id.get(mid)
            if not p:
                raise RuntimeError("sites.json 无此 sunrise 项目")
            plan = sunrise_release(mid, p.get("mod_id") or mid,
                                   p.get("repository"), p.get("repo_path", "."))
        else:
            p = horizon_by_id.get(mid)
            if not p:
                raise RuntimeError("sites.json 无此 horizon 项目")
            plan = horizon_release(p)
        if "error" in plan:
            raise RuntimeError(plan["error"])
        data = get(plan["url"])
        dest = os.path.join(ROOT, "mods", mid)
        n = unpack(data, dest)
        rec = {
            "site": site,
            "mod_id": (p.get("mod_id") if site == "sunrise" else mid),
            "state": "fetched",
            "version": plan.get("version") or entry.get("version", ""),
            "source_url": plan["url"],
            "repository": plan.get("repo"),
            "repo_path": plan.get("repo_path", "."),
            "files": n,
            "sha256": sha256(data),
            "bytes": len(data),
            "fetched_at": datetime.now(timezone.utc).isoformat(),
        }
        print(f"[fetch_mods] {mid} ← {plan['url'].rsplit('/', 1)[-1]} ({n} 文件)", flush=True)
        return mid, rec, None
    except Exception as e:
        rec = {
            "site": site, "state": "fetch-failed",
            "error": str(e)[:300],
            "at": datetime.now(timezone.utc).isoformat(),
        }
        print(f"[fetch_mods] {mid} 失败: {e}", flush=True)
        return mid, rec, str(e)


def main() -> int:
    allow = load_json(ALLOW, {"mods": []})
    sites = load_json(SITES, {})
    status = load_json(STATUS, {"mods": {}})
    sunrise_by_id = {p["id"]: p for p in sites.get("sunrise", {}).get("projects", [])}
    horizon_by_id = {p["slug"]: p for p in sites.get("horizon", {}).get("projects", [])}

    force = "--force" in sys.argv
    site_filter = None
    if "--site" in sys.argv:
        site_filter = sys.argv[sys.argv.index("--site") + 1]
    ok = fail = skip = 0
    todo: list[dict] = []
    for entry in allow.get("mods", []):
        mid, site = entry["id"], entry.get("site", "sunrise")
        if site_filter and site != site_filter:
            skip += 1
            continue
        if not entry.get("enabled", True):
            status["mods"].setdefault(mid, {"site": site, "state": "disabled"})
            skip += 1
            continue
        rec = status["mods"].get(mid, {})
        # 已过抓取阶段的状态（fetched/gen-ok/built-ok/build-failed）都受保护：
        # 只有 --force 或上一轮是 fetch-failed/gen-failed 才重抓。
        if rec.get("state") in ("fetched", "gen-ok", "gen-failed", "built-ok", "build-failed") and not force:
            skip += 1
            continue
        todo.append(entry)
    # 批量扩容后是几百个条目：线程池并行（8 workers；GitHub API 限流 5000/h
    # 充裕，dl.playhorizon.dev 直连）。结果统一合并回 status。
    if todo:
        workers = 8 if len(todo) > 4 else len(todo)
        from concurrent.futures import ThreadPoolExecutor
        with ThreadPoolExecutor(max_workers=workers) as ex:
            futs = [ex.submit(fetch_one, e, sunrise_by_id, horizon_by_id) for e in todo]
            for fut in futs:
                mid, rec, err = fut.result()
                status["mods"][mid] = rec
                if err:
                    fail += 1
                else:
                    ok += 1
    json.dump(status, open(STATUS, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    print(f"[fetch_mods] 完成：新抓 {ok} / 失败 {fail} / 跳过 {skip} → status.json")
    # 批量模式下个别失败是常态（上游仓库没了/改名了）：全部失败才算脚本报错，
    # 否则 workflow 的 needs 链会被个别失败打断。
    if ok == 0 and fail > 0:
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
