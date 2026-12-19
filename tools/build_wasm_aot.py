#!/usr/bin/env python3
"""Compile fetched Sunrise (.smod) and Horizon (.hmod) source mods into
Sunrise 26.3 WASM AOT `.smod` packages using `cargo-sunrise-mod build --wasm`.

Outputs:
  - <out>/<slug>-<version>-wasm.smod  (ready for GitHub Release upload)
  - wasm-aot-index.json               (consumed by Quartz Launcher / native_mods.rs)
  - wasm-aot-status.json              (incremental cache keyed by engine_commit + source_sha256)
  - WASM-AOT-REPORT.md                (human-readable build summary)
"""
from __future__ import annotations

import argparse
import datetime
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MODS_DIR = ROOT / "mods"
STATUS_PATH = ROOT / "status.json"
MODS_LIST_PATH = ROOT / "mods.json"
WASM_INDEX_PATH = ROOT / "wasm-aot-index.json"
WASM_STATUS_PATH = ROOT / "wasm-aot-status.json"
REPORT_PATH = ROOT / "WASM-AOT-REPORT.md"

DEFAULT_REPO = "Gsjsjzhznsz/sunrise-aot-mods"
DEFAULT_TAG = "wasm-aot-latest"


def now_iso() -> str:
    return datetime.datetime.now(datetime.timezone.utc).isoformat()


def load_json(path: Path, default):
    if not path.exists():
        return default
    return json.loads(path.read_text(encoding="utf-8"))


def save_json(path: Path, data) -> None:
    path.write_text(
        json.dumps(data, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )


def git_rev_short(repo_dir: Path) -> str:
    try:
        out = subprocess.check_output(
            ["git", "-C", str(repo_dir), "rev-parse", "--short=12", "HEAD"],
            text=True,
            stderr=subprocess.DEVNULL,
        ).strip()
        return out or "unknown"
    except Exception:
        return "unknown"


def git_rev_full(repo_dir: Path) -> str:
    try:
        out = subprocess.check_output(
            ["git", "-C", str(repo_dir), "rev-parse", "HEAD"],
            text=True,
            stderr=subprocess.DEVNULL,
        ).strip()
        return out or "unknown"
    except Exception:
        return "unknown"


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 16), b""):
            h.update(chunk)
    return h.hexdigest()


def dir_fingerprint(mod_dir: Path) -> str:
    """Deterministic SHA-256 over Cargo.toml, manifest, and src/."""
    h = hashlib.sha256()
    for rel in sorted(
        p.relative_to(mod_dir)
        for p in mod_dir.rglob("*")
        if p.is_file() and ".git" not in p.parts and "target" not in p.parts
    ):
        h.update(rel.as_posix().encode("utf-8"))
        h.update(b"\0")
        h.update((mod_dir / rel).read_bytes())
        h.update(b"\0")
    return h.hexdigest()


def strip_native_section(toml_text: str) -> str:
    """Remove `[native]` table (and its key-value lines) from sunrise-mod.toml
    so `cargo-sunrise-mod build --wasm` does not also invoke native `dev::build()`."""
    lines = toml_text.splitlines(keepends=True)
    out: list[str] = []
    in_native = False
    for line in lines:
        stripped = line.strip()
        if stripped.startswith("[") and not stripped.startswith("[["):
            header = stripped.strip("[]").strip()
            if header in ("native", "dependencies") or header.startswith(("native.", "dependencies.")):
                in_native = True
                continue
            else:
                in_native = False
        elif stripped.startswith("[["):
            header = stripped.strip("[]").strip()
            if header in ("native", "dependencies") or header.startswith(("native.", "dependencies.")):
                in_native = True
                continue
            else:
                in_native = False
        if not in_native:
            out.append(line)
    return "".join(out)


def rewrite_cargo_toml(cargo_text: str, api_crate_dir: Path, engine_commit_full: str) -> tuple[str, list[str]]:
    """Point `sunrise-mod-api` (or `horizon-mod-api` / aliased `mod_api`) directly at the local
    Sunrise engine tree's `crates/sunrise-mod-api` under the single canonical key `sunrise-mod-api`
    so `sdk_fetch::game_tree()` resolves the local engine workspace without triggering Cargo's
    duplicate-crate-dependency error. Returns `(new_cargo_toml, rust_aliases_for_lib_rs)`."""
    api_path = api_crate_dir.resolve().as_posix()
    aliases: list[str] = []

    def record_alias(dep_key: str) -> None:
        rust_ident = dep_key.replace("-", "_")
        if rust_ident != "sunrise_mod_api" and rust_ident not in aliases:
            aliases.append(rust_ident)

    # Replace single-line `sunrise-mod-api = ...` or `horizon-mod-api = ...`
    def repl_direct(m: re.Match) -> str:
        record_alias(m.group(2))
        return f'{m.group(1)}sunrise-mod-api = {{ path = "{api_path}" }}'

    pattern = re.compile(
        r'^(\s*)(sunrise-mod-api|horizon-mod-api)\s*=\s*(\{[^\n]*\}|"[^"]*")\s*$',
        re.MULTILINE,
    )
    new_text = pattern.sub(repl_direct, cargo_text)

    # Also handle aliased `package = "sunrise-mod-api"` or `package = "horizon-mod-api"`
    def repl_alias(m: re.Match) -> str:
        record_alias(m.group(2))
        return f'{m.group(1)}sunrise-mod-api = {{ path = "{api_path}" }}'

    alias_pattern = re.compile(
        r'^(\s*)([A-Za-z0-9_-]+)\s*=\s*\{[^\n]*package\s*=\s*"(?:sunrise-mod-api|horizon-mod-api)"[^\n]*\}\s*$',
        re.MULTILINE,
    )
    new_text = alias_pattern.sub(repl_alias, new_text)

    # Also handle `[dependencies.sunrise-mod-api]` / `[dependencies.horizon-mod-api]` table syntax
    table_pattern = re.compile(
        r'(?ms)^\[dependencies\.(sunrise-mod-api|horizon-mod-api)\]\s*\n(?:(?!\[).*\n?)*'
    )
    def repl_table(m: re.Match) -> str:
        record_alias(m.group(1))
        return f'[dependencies.sunrise-mod-api]\npath = "{api_path}"\n'

    new_text = table_pattern.sub(repl_table, new_text)

    # Deduplicate if a Cargo.toml somehow listed both sunrise-mod-api and horizon-mod-api
    seen_dep = False
    dedup_lines: list[str] = []
    for line in new_text.splitlines(keepends=True):
        if re.match(r'^\s*sunrise-mod-api\s*=\s*\{\s*path\s*=', line):
            if seen_dep:
                continue
            seen_dep = True
        dedup_lines.append(line)
    new_text = "".join(dedup_lines)

    # Ensure [dependencies] has `sunrise-mod-api = { path = ... }` if none was present
    if not re.search(r'^\s*sunrise-mod-api\s*=|^\[dependencies\.sunrise-mod-api\]', new_text, re.MULTILINE):
        if re.search(r'^\[dependencies\]\s*$', new_text, re.MULTILINE):
            new_text = re.sub(
                r'(^\[dependencies\]\s*$)',
                rf'\1\nsunrise-mod-api = {{ path = "{api_path}" }}',
                new_text,
                count=1,
                flags=re.MULTILINE,
            )
        else:
            new_text = new_text.rstrip() + f'\n\n[dependencies]\nsunrise-mod-api = {{ path = "{api_path}" }}\n'

    # Ensure [package.metadata.sunrise] sdk = "<40-hex>" is set for cargo-sunrise-mod
    if "[package.metadata.sunrise]" not in new_text and len(engine_commit_full) == 40:
        new_text = new_text.rstrip() + f'\n\n[package.metadata.sunrise]\nsdk = "{engine_commit_full}"\n'
    elif "[package.metadata.sunrise]" in new_text and len(engine_commit_full) == 40:
        new_text = re.sub(
            r'(?ms)(\[package\.metadata\.sunrise\][^\[]*?sdk\s*=\s*)"[^"]*"',
            rf'\1"{engine_commit_full}"',
            new_text,
        )

    # Declare an empty [workspace] table so Cargo treats the staged mod inside
    # `<engine>/.wasm_aot_stage/` as its own workspace instead of failing with
    # "current package believes it's in a workspace when it's not".
    if not re.search(r'^\[workspace\]', new_text, re.MULTILINE):
        new_text = new_text.rstrip() + "\n\n[workspace]\n"

    return new_text, aliases


def inject_extern_aliases(lib_rs: Path, aliases: list[str]) -> None:
    """Inject `extern crate sunrise_mod_api as <alias>;` after any leading `#![...]`
    inner attributes or doc comments in `src/lib.rs`."""
    if not aliases or not lib_rs.exists():
        return
    lines = lib_rs.read_text(encoding="utf-8", errors="replace").splitlines(keepends=True)
    insert_at = 0
    in_block_comment = False
    for idx, line in enumerate(lines):
        s = line.strip()
        if in_block_comment:
            if "*/" in s:
                in_block_comment = False
            insert_at = idx + 1
            continue
        if not s or s.startswith("//") or s.startswith("#!["):
            insert_at = idx + 1
            continue
        if s.startswith("/*"):
            if "*/" not in s:
                in_block_comment = True
            insert_at = idx + 1
            continue
        break
    stmts = [f"extern crate mod_api as {a};\n" for a in aliases if a != "mod_api"]
    lines[insert_at:insert_at] = stmts
    lib_rs.write_text("".join(lines), encoding="utf-8")


def sanitize_filename(s: str) -> str:
    return re.sub(r"[^A-Za-z0-9._-]+", "-", s).strip("-") or "mod"


def summarize_error(stderr: str, stdout: str) -> str:
    combined = (stderr + "\n" + stdout).splitlines()
    errs = [l.strip() for l in combined if "error[" in l or l.strip().startswith("error:")]
    if errs:
        return " | ".join(errs[:4])[:400]
    tail = [l.strip() for l in combined if l.strip()][-4:]
    return " | ".join(tail)[:400] or "unknown build error"


def stage_mod(mod_dir: Path, stage_dir: Path, api_crate_dir: Path, engine_commit_full: str) -> tuple[bool, dict, str]:
    """Copy mod source to `stage_dir`, rewrite Cargo.toml + sunrise-mod.toml.
    Returns `(ok, manifest_dict, err_msg)`."""
    if not (mod_dir / "Cargo.toml").exists() or not (mod_dir / "src").exists():
        return False, {}, "missing Cargo.toml or src/"

    shutil.copytree(
        mod_dir,
        stage_dir,
        ignore=shutil.ignore_patterns(".git", "target", ".sunrise", "Cargo.lock"),
    )

    # Ensure sunrise-mod.toml exists (convert horizon-mod.toml if present)
    sm_toml = stage_dir / "sunrise-mod.toml"
    hm_toml = stage_dir / "horizon-mod.toml"
    if not sm_toml.exists() and hm_toml.exists():
        sm_toml.write_text(hm_toml.read_text(encoding="utf-8", errors="replace"), encoding="utf-8")

    if not sm_toml.exists():
        return False, {}, "missing sunrise-mod.toml / horizon-mod.toml"

    raw_manifest = sm_toml.read_text(encoding="utf-8", errors="replace")
    cleaned_manifest = strip_native_section(raw_manifest)
    sm_toml.write_text(cleaned_manifest, encoding="utf-8")

    try:
        manifest = tomllib.loads(cleaned_manifest)
    except Exception as exc:
        return False, {}, f"invalid sunrise-mod.toml: {exc}"

    cargo_path = stage_dir / "Cargo.toml"
    raw_cargo = cargo_path.read_text(encoding="utf-8", errors="replace")
    rewritten_cargo, api_aliases = rewrite_cargo_toml(raw_cargo, api_crate_dir, engine_commit_full)
    cargo_path.write_text(rewritten_cargo, encoding="utf-8")
    if api_aliases:
        inject_extern_aliases(stage_dir / "src" / "lib.rs", api_aliases)

    # Remove nested Cargo.lock if any
    lock_path = stage_dir / "Cargo.lock"
    if lock_path.exists():
        lock_path.unlink()

    return True, manifest, ""


def verify_wasm_smod(smod_path: Path) -> tuple[bool, int, str]:
    """Verify the built `.smod` archive contains both `sunrise-mod.toml` and `mod.wasm`."""
    try:
        with zipfile.ZipFile(smod_path, "r") as zf:
            names = set(zf.namelist())
            if "mod.wasm" not in names:
                return False, 0, "archive missing mod.wasm"
            if "sunrise-mod.toml" not in names:
                return False, 0, "archive missing sunrise-mod.toml"
            wasm_size = zf.getinfo("mod.wasm").file_size
            if wasm_size < 64:
                return False, wasm_size, f"mod.wasm too small ({wasm_size} bytes)"
            return True, wasm_size, ""
    except Exception as exc:
        return False, 0, f"corrupt smod zip: {exc}"


def build_one(
    slug: str,
    mod_dir: Path,
    tool_bin: Path,
    engine_dir: Path,
    api_crate_dir: Path,
    engine_commit_full: str,
    shared_target_dir: Path,
    out_dir: Path,
    timeout_sec: int,
) -> tuple[bool, dict, str]:
    stage_root = engine_dir / ".wasm_aot_stage"
    stage_root.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=f"mod-{sanitize_filename(slug)}-", dir=str(stage_root)) as tmp:
        stage_dir = Path(tmp) / "mod"
        ok, manifest, err = stage_mod(mod_dir, stage_dir, api_crate_dir, engine_commit_full)
        if not ok:
            return False, {}, err

        mod_id = str(manifest.get("id") or slug)
        version = str(manifest.get("version") or "0.0.0")
        name = str(manifest.get("name") or slug)

        # `cargo-sunrise-mod` resolves `PackageOutput::in_project(&root)` as `<stage_dir>/target/sunrise-mod`,
        # ignores outer CARGO_TARGET_DIR, AND rejects a symlinked `./target` ("./target is not a real directory").
        # Atomically move `shared_target_dir` into `<stage_dir>/target` as a real directory for the build,
        # then move it back in `finally:` so `-Zbuild-std` and `sunrise-mod-api` compile only once.
        shared_target_dir.mkdir(parents=True, exist_ok=True)
        group_dir = shared_target_dir / "sunrise-mod" / "group"
        if group_dir.exists():
            shutil.rmtree(group_dir, ignore_errors=True)
        stage_target = stage_dir / "target"
        if stage_target.exists() or stage_target.is_symlink():
            if stage_target.is_symlink() or stage_target.is_file():
                stage_target.unlink()
            else:
                shutil.rmtree(stage_target, ignore_errors=True)
        shutil.move(str(shared_target_dir), str(stage_target))

        env = os.environ.copy()
        env["CARGO_TARGET_DIR"] = str(stage_target)
        env["CARGO_TERM_COLOR"] = "never"

        cmd = [str(tool_bin), "build", "--wasm"]
        try:
            proc = subprocess.run(
                cmd,
                cwd=str(stage_dir),
                env=env,
                capture_output=True,
                text=True,
                timeout=timeout_sec,
            )
        except subprocess.TimeoutExpired:
            return False, {}, f"timeout after {timeout_sec}s"
        except Exception as exc:
            return False, {}, f"spawn failed: {exc}"
        finally:
            if stage_target.exists() and not shared_target_dir.exists():
                shutil.move(str(stage_target), str(shared_target_dir))

        if proc.returncode != 0:
            return False, {}, summarize_error(proc.stderr, proc.stdout)

        # Locate built .smod under shared_target_dir/sunrise-mod or stage_dir/target/sunrise-mod
        candidates: list[Path] = []
        for base in [
            stage_dir / "target" / "sunrise-mod",
            shared_target_dir / "sunrise-mod",
        ]:
            if base.exists():
                candidates.extend(sorted(base.glob("*.smod"), key=lambda p: p.stat().st_mtime, reverse=True))

        # Prefer matching mod_id filename, else newest .smod
        chosen: Path | None = None
        for c in candidates:
            if mod_id in c.name or slug in c.name:
                chosen = c
                break
        if chosen is None and candidates:
            chosen = candidates[0]
        if chosen is None:
            return False, {}, "build succeeded but no .smod output found"

        valid, wasm_size, verr = verify_wasm_smod(chosen)
        if not valid:
            return False, {}, verr

        out_name = f"{sanitize_filename(slug)}-{sanitize_filename(version)}-wasm.smod"
        out_path = out_dir / out_name
        shutil.copy2(chosen, out_path)

        # Remove the intermediate smod in shared_target_dir so next mod cannot accidentally pick it up
        try:
            if chosen.parent == shared_target_dir / "sunrise-mod":
                chosen.unlink()
        except OSError:
            pass

        info = {
            "slug": slug,
            "mod_id": mod_id,
            "name": name,
            "version": version,
            "asset_name": out_name,
            "size": out_path.stat().st_size,
            "wasm_size": wasm_size,
            "sha256": sha256_file(out_path),
            "side": str(manifest.get("side") or "both"),
        }
        return True, info, ""


def write_report(
    engine_commit: str,
    repo: str,
    release_tag: str,
    status_mods: dict,
    index_mods: dict,
) -> None:
    ok_list = sorted(index_mods.values(), key=lambda x: x["slug"])
    fail_list = sorted(
        [(k, v) for k, v in status_mods.items() if v.get("state") != "ok"],
        key=lambda kv: kv[0],
    )
    lines = [
        "# Sunrise 26.3 WASM AOT 构建报告",
        "",
        f"- 更新时间：`{now_iso()}`",
        f"- Sunrise 引擎提交：`{engine_commit}`",
        f"- Release：`https://github.com/{repo}/releases/tag/{release_tag}`",
        f"- 成功编译：**{len(ok_list)}** 个 | 失败/跳过：**{len(fail_list)}** 个",
        "",
        "## 已编译 WASM AOT 模组（iOS / Android 移动端直跑）",
        "",
        "| Slug | Mod ID | 版本 | `.smod` 大小 | `mod.wasm` | SHA-256 (前 12 位) |",
        "| --- | --- | --- | ---: | ---: | --- |",
    ]
    for m in ok_list:
        smod_kb = m["size"] / 1024.0
        wasm_kb = m.get("wasm_size", 0) / 1024.0
        lines.append(
            f"| `{m['slug']}` | `{m['mod_id']}` | `{m['version']}` | {smod_kb:.1f} KiB | {wasm_kb:.1f} KiB | `{m['sha256'][:12]}` |"
        )

    if fail_list:
        lines.extend([
            "",
            "## 未通过编译（前 60 条）",
            "",
            "| Slug | 站点 | 状态 | 原因 |",
            "| --- | --- | --- | --- |",
        ])
        for slug, v in fail_list[:60]:
            err = str(v.get("error", "")).replace("|", "\\|").replace("\n", " ")[:140]
            lines.append(f"| `{slug}` | `{v.get('site', '')}` | `{v.get('state', '')}` | {err} |")

    REPORT_PATH.write_text("\n".join(lines) + "\n", encoding="utf-8")


def main() -> int:
    ap = argparse.ArgumentParser(description="Build Sunrise 26.3 WASM AOT .smod packages")
    ap.add_argument("--engine", required=True, help="Path to third_party/sunrise checkout")
    ap.add_argument("--tool", required=True, help="Path to cargo-sunrise-mod binary")
    ap.add_argument("--out", default="dist-wasm-aot", help="Output directory for built .smod files")
    ap.add_argument("--repo", default=DEFAULT_REPO, help="GitHub repo owner/name for download URLs")
    ap.add_argument("--release-tag", default=DEFAULT_TAG, help="GitHub Release tag")
    ap.add_argument("--site", choices=["sunrise", "horizon", "all"], default="sunrise",
                    help="Which site's mods to compile (default: sunrise)")
    ap.add_argument("--only", help="Comma-separated list of mod slugs to build")
    ap.add_argument("--limit", type=int, default=0, help="Max number of mods to compile in this run (0=unlimited)")
    ap.add_argument("--timeout", type=int, default=240, help="Per-mod build timeout in seconds")
    ap.add_argument("--force", action="store_true", help="Rebuild even if engine_commit + source_sha256 unchanged")
    ap.add_argument("--retry-failed", action="store_true", help="Retry mods that failed on the same engine_commit")
    ap.add_argument("--target-dir", default="/tmp/sunrise-wasm-aot-target", help="Shared CARGO_TARGET_DIR")
    args = ap.parse_args()

    engine_dir = Path(args.engine).resolve()
    api_crate_dir = engine_dir / "crates" / "sunrise-mod-api"
    tool_bin = Path(args.tool).resolve()
    out_dir = Path(args.out).resolve()
    shared_target_dir = Path(args.target_dir).resolve()

    if not api_crate_dir.exists():
        print(f"ERROR: sunrise-mod-api not found at {api_crate_dir}", file=sys.stderr)
        return 2
    if not tool_bin.exists():
        print(f"ERROR: cargo-sunrise-mod binary not found at {tool_bin}", file=sys.stderr)
        return 2

    out_dir.mkdir(parents=True, exist_ok=True)
    shared_target_dir.mkdir(parents=True, exist_ok=True)

    engine_commit = git_rev_short(engine_dir)
    engine_commit_full = git_rev_full(engine_dir)
    print(f"Engine: {engine_dir} (commit {engine_commit})", flush=True)

    fetch_status = load_json(STATUS_PATH, {"mods": {}}).get("mods", {})
    allowlist = load_json(MODS_LIST_PATH, {"mods": []}).get("mods", [])
    prev_status = load_json(WASM_STATUS_PATH, {"mods": {}}).get("mods", {})
    prev_index = load_json(WASM_INDEX_PATH, {"mods": {}}).get("mods", {})

    only_set = set(s.strip() for s in args.only.split(",") if s.strip()) if args.only else None

    candidates: list[tuple[str, str]] = []
    for entry in allowlist:
        if not entry.get("enabled", True):
            continue
        slug = entry["id"]
        site = entry.get("site", "sunrise")
        if args.site != "all" and site != args.site:
            continue
        if only_set and slug not in only_set:
            continue
        if (MODS_DIR / slug / "Cargo.toml").exists() and (MODS_DIR / slug / "src").exists():
            candidates.append((slug, site))

    print(f"Candidates ({args.site}): {len(candidates)} source mods", flush=True)

    new_status = dict(prev_status)
    new_index = dict(prev_index)
    built_now = 0
    ok_now = 0
    fail_now = 0
    skipped_cached = 0

    for idx, (slug, site) in enumerate(candidates, 1):
        mod_dir = MODS_DIR / slug
        src_hash = fetch_status.get(slug, {}).get("sha256") or dir_fingerprint(mod_dir)
        prev = prev_status.get(slug)

        if not args.force and prev and prev.get("engine_commit") == engine_commit and prev.get("source_sha256") == src_hash:
            if prev.get("state") == "ok" and slug in prev_index:
                skipped_cached += 1
                continue
            if prev.get("state") == "failed" and not args.retry_failed:
                skipped_cached += 1
                continue

        if args.limit and built_now >= args.limit:
            break

        built_now += 1
        print(f"[{idx}/{len(candidates)}] Building {slug} ({site}) ...", flush=True)
        ok, info, err = build_one(
            slug=slug,
            mod_dir=mod_dir,
            tool_bin=tool_bin,
            engine_dir=engine_dir,
            api_crate_dir=api_crate_dir,
            engine_commit_full=engine_commit_full,
            shared_target_dir=shared_target_dir,
            out_dir=out_dir,
            timeout_sec=args.timeout,
        )

        if ok:
            ok_now += 1
            download_url = (
                f"https://github.com/{args.repo}/releases/download/"
                f"{args.release_tag}/{info['asset_name']}"
            )
            entry_record = {
                "slug": slug,
                "mod_id": info["mod_id"],
                "name": info["name"],
                "site": site,
                "version": info["version"],
                "asset_name": info["asset_name"],
                "download_url": download_url,
                "sha256": info["sha256"],
                "size": info["size"],
                "wasm_size": info["wasm_size"],
                "side": info["side"],
                "engine_commit": engine_commit,
                "source_sha256": src_hash,
                "built_at": now_iso(),
            }
            new_index[slug] = entry_record
            new_status[slug] = {
                "site": site,
                "state": "ok",
                "version": info["version"],
                "asset_name": info["asset_name"],
                "sha256": info["sha256"],
                "size": info["size"],
                "wasm_size": info["wasm_size"],
                "engine_commit": engine_commit,
                "source_sha256": src_hash,
                "built_at": entry_record["built_at"],
            }
            print(f"  OK: {info['asset_name']} ({info['size']} bytes, wasm {info['wasm_size']} bytes)", flush=True)
        else:
            fail_now += 1
            new_status[slug] = {
                "site": site,
                "state": "failed",
                "engine_commit": engine_commit,
                "source_sha256": src_hash,
                "error": err,
                "built_at": now_iso(),
            }
            print(f"  FAIL: {err}", flush=True)

    # Prune index entries whose engine_commit no longer matches current engine
    stale_slugs = [
        slug for slug, rec in list(new_index.items())
        if rec.get("engine_commit") != engine_commit
    ]
    for slug in stale_slugs:
        del new_index[slug]

    save_json(
        WASM_INDEX_PATH,
        {
            "schema": 1,
            "updated_at": now_iso(),
            "engine_commit": engine_commit,
            "engine_commit_full": engine_commit_full,
            "release_tag": args.release_tag,
            "repo": args.repo,
            "total": len(new_index),
            "mods": dict(sorted(new_index.items())),
        },
    )
    save_json(
        WASM_STATUS_PATH,
        {
            "updated_at": now_iso(),
            "engine_commit": engine_commit,
            "mods": dict(sorted(new_status.items())),
        },
    )
    write_report(engine_commit, args.repo, args.release_tag, new_status, new_index)

    print(
        f"Summary: built={built_now} (ok={ok_now}, fail={fail_now}), "
        f"cached={skipped_cached}, total_index={len(new_index)}",
        flush=True,
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
