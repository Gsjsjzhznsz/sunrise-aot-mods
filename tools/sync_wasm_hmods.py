#!/usr/bin/env python3
"""Sync verified prebuilt Horizon/NCLR `.hmod` WASM packages (compatible with
Quartz Launcher's native zero-JIT `wasmi` dylink.0 runtime) into
`wasm-aot-index.json`, `WASM-AOT-REPORT.md`, and `<out>/` for GitHub Release
`wasm-aot-latest`.

Preserves any previously built `.smod` entries already published in
`wasm-aot-index.json` while adding/updating all verified `.hmod` entries from
`quartz-sunrise-26-3-web` `gh-pages` (`market/nclr-catalog.json`).
"""
from __future__ import annotations

import argparse
import datetime
import hashlib
import json
import re
import urllib.request
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WASM_INDEX_PATH = ROOT / "wasm-aot-index.json"
REPORT_PATH = ROOT / "WASM-AOT-REPORT.md"

CATALOG_URL = (
    "https://raw.githubusercontent.com/Gsjsjzhznsz/"
    "quartz-sunrise-26-3-web/gh-pages/market/nclr-catalog.json"
)
DEFAULT_REPO = "Gsjsjzhznsz/sunrise-aot-mods"
DEFAULT_TAG = "wasm-aot-latest"
UA = "sunrise-aot-mods/2.0"


def now_iso() -> str:
    return datetime.datetime.now(datetime.timezone.utc).isoformat()


def sanitize_filename(s: str) -> str:
    return re.sub(r"[^A-Za-z0-9._-]+", "-", s).strip("-") or "mod"


def fetch_bytes(url: str, timeout: int = 30) -> bytes:
    req = urllib.request.Request(url, headers={"User-Agent": UA})
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return resp.read()


def inspect_hmod(path: Path) -> tuple[bool, int, str]:
    try:
        with zipfile.ZipFile(path, "r") as zf:
            names = set(zf.namelist())
            has_manifest = "horizon-mod.toml" in names or "sunrise-mod.toml" in names
            if not has_manifest:
                return False, 0, "missing horizon-mod.toml / sunrise-mod.toml"
            wasm_size = zf.getinfo("mod.wasm").file_size if "mod.wasm" in names else 0
            return True, wasm_size, ""
    except Exception as exc:
        return False, 0, f"corrupt zip: {exc}"


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True, help="Output dir for Release upload assets")
    ap.add_argument("--engine-commit", default="cad09535", help="Short engine commit")
    ap.add_argument("--engine-commit-full", default="", help="Full 40-hex engine commit")
    ap.add_argument("--repo", default=DEFAULT_REPO)
    ap.add_argument("--release-tag", default=DEFAULT_TAG)
    ap.add_argument("--only", default="", help="Comma-separated slugs to sync")
    args = ap.parse_args()

    out_dir = Path(args.out)
    out_dir.mkdir(parents=True, exist_ok=True)
    only_set = {s.strip() for s in args.only.split(",") if s.strip()}

    prev_index = (
        json.loads(WASM_INDEX_PATH.read_text(encoding="utf-8"))
        if WASM_INDEX_PATH.exists()
        else {}
    )
    mods_map: dict[str, dict] = dict(prev_index.get("mods", {}))

    catalog = json.loads(fetch_bytes(CATALOG_URL).decode("utf-8"))
    entries = catalog.get("mods", [])
    print(f"[sync-wasm-hmods] fetched {len(entries)} catalog entries from nclr-catalog.json")

    synced = 0
    reused = 0
    failed: list[tuple[str, str]] = []

    for item in entries:
        slug = str(item.get("slug") or item.get("internalId") or "").strip()
        if not slug:
            continue
        if only_set and slug not in only_set:
            continue
        versions = item.get("versions") or []
        if not versions:
            continue
        v0 = versions[0]
        finfo = v0.get("file") or {}
        url = finfo.get("url")
        if not url:
            continue

        version = str(v0.get("version") or "0.0.0")
        expected_sha = str(finfo.get("sha256") or "").lower()
        mod_id = str(item.get("internalId") or slug)
        name = str(item.get("name") or slug)
        side = str(v0.get("side") or "both")
        asset_name = f"{sanitize_filename(slug)}-{sanitize_filename(version)}.hmod"
        dl_url = f"https://github.com/{args.repo}/releases/download/{args.release_tag}/{asset_name}"

        existing = mods_map.get(slug)
        if (
            existing
            and expected_sha
            and existing.get("sha256") == expected_sha
            and existing.get("asset_name") == asset_name
        ):
            reused += 1
            continue

        try:
            raw = fetch_bytes(url, timeout=45)
        except Exception as exc:
            failed.append((slug, f"download failed: {exc}"))
            print(f"  FAIL {slug}: download failed: {exc}")
            continue

        actual_sha = hashlib.sha256(raw).hexdigest()
        if expected_sha and actual_sha != expected_sha:
            failed.append((slug, f"sha256 mismatch ({actual_sha[:12]} != {expected_sha[:12]})"))
            print(f"  FAIL {slug}: sha256 mismatch")
            continue

        dest = out_dir / asset_name
        dest.write_bytes(raw)
        ok, wasm_size, err = inspect_hmod(dest)
        if not ok:
            dest.unlink(missing_ok=True)
            failed.append((slug, err))
            print(f"  FAIL {slug}: {err}")
            continue

        mods_map[slug] = {
            "slug": slug,
            "mod_id": mod_id,
            "name": name,
            "site": "horizon",
            "version": version,
            "asset_name": asset_name,
            "download_url": dl_url,
            "sha256": actual_sha,
            "size": len(raw),
            "wasm_size": wasm_size,
            "side": side,
            "engine_commit": args.engine_commit,
            "built_at": now_iso(),
        }
        synced += 1
        print(f"  OK   {slug} ({version}, {len(raw) / 1024:.1f} KiB, wasm={wasm_size / 1024:.1f} KiB)")

    index_obj = {
        "schema": 1,
        "updated_at": now_iso(),
        "engine_commit": args.engine_commit,
        "engine_commit_full": args.engine_commit_full or args.engine_commit,
        "release_tag": args.release_tag,
        "repo": args.repo,
        "total": len(mods_map),
        "mods": dict(sorted(mods_map.items())),
    }
    WASM_INDEX_PATH.write_text(
        json.dumps(index_obj, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )

    lines = [
        "# Sunrise / Horizon 26.3 WASM 模组索引报告",
        "",
        f"- 更新时间：`{index_obj['updated_at']}`",
        f"- Sunrise 引擎提交：`{args.engine_commit}`（`quartz-sunrise-26-3-web` `wasm-port` + 本地零 JIT `wasmi`）",
        f"- Release：`https://github.com/{args.repo}/releases/tag/{args.release_tag}`",
        f"- 可用模组：**{len(mods_map)}** 个（本次新增/更新 **{synced}**，复用 **{reused}**，失败 **{len(failed)}**）",
        "",
        "## 已发布 WASM 模组（iOS / Android 本地 wasmi 免 JIT 直跑）",
        "",
        "| Slug | Mod ID | 站点 | 版本 | 包大小 | `mod.wasm` | SHA-256 (前 12 位) |",
        "| --- | --- | --- | --- | ---: | ---: | --- |",
    ]
    for slug, m in sorted(mods_map.items()):
        lines.append(
            f"| `{slug}` | `{m.get('mod_id', slug)}` | `{m.get('site', 'horizon')}` | `{m.get('version', '')}` "
            f"| {m.get('size', 0) / 1024:.1f} KiB | {m.get('wasm_size', 0) / 1024:.1f} KiB | `{str(m.get('sha256', ''))[:12]}` |"
        )
    if failed:
        lines += ["", "## 同步失败", "", "| Slug | 原因 |", "| --- | --- |"]
        for slug, reason in failed[:60]:
            lines.append(f"| `{slug}` | {reason.replace('|', '/')} |")
    REPORT_PATH.write_text("\n".join(lines) + "\n", encoding="utf-8")

    print(f"Summary: total={len(mods_map)}, synced={synced}, reused={reused}, failed={len(failed)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
