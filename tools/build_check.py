#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""把 bundle 应用到引擎树，逐模组 wasm32 编译检查，剪除失败项，产出构建报告。

用法：python3 tools/build_check.py --engine <引擎仓库路径> [--engine-ref wasm-port]
前提：引擎树已安装 nightly-2026-10-14 + rust-src + wasm32 目标，std 补丁已应用
（CI 里由 workflow 步骤完成；本地可用 web/setup-toolchain.sh）。

流程：
1. bundle/mods/* → 引擎 extras/mods/（workspace 的 "extras/mods/*" glob 自动纳管）
   bundle/wasm-builtins/{Cargo.toml,src/lib.rs} → 引擎 web/wasm-builtins/
2. 逐模组 `cargo check -p <crate> --target wasm32-unknown-unknown`（共享依赖缓存）
3. 失败项：从引擎树与 bundle 剪除，state=build-failed（带错误尾段）
4. 重跑 gen_bundle（只含通过项）→ 终检 `-p sunrise-web-builtins`
5. bundle/BUILD-REPORT.md（诚实表格）
"""
from __future__ import annotations
import argparse
import json
import os
import shutil
import subprocess
import sys
from datetime import datetime, timezone

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
STATUS = os.path.join(ROOT, "status.json")

CI_ENV = {
    "RUSTC_BOOTSTRAP": "1",
    "CARGO_INCREMENTAL": "0",
    "CARGO_PROFILE_DEV_DEBUG": "false",
    "CARGO_PROFILE_DEV_PANIC": "abort",
    "CARGO_PROFILE_DEV_DEBUG_ASSERTIONS": "false",
    "CARGO_PROFILE_DEV_OVERFLOW_CHECKS": "false",
    "CARGO_PROFILE_RELEASE_LTO": "off",
    "CARGO_PROFILE_RELEASE_PANIC": "abort",
    "RUSTFLAGS": ('--cfg getrandom_backend="wasm_js" '
                  "-C target-feature=+atomics,+bulk-memory,+mutable-globals,+simd128 "
                  "-C link-arg=--shared-memory -C link-arg=--import-memory "
                  "-C link-arg=--max-memory=4294967296 -C link-arg=--initial-memory=536870912"),
}


def run(cmd: list[str], cwd: str, timeout: int = 1500) -> tuple[int, str]:
    env = {**os.environ, **CI_ENV}
    p = subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, text=True, timeout=timeout)
    return p.returncode, (p.stdout or "") + (p.stderr or "")


def error_tail(out: str, crate: str) -> str:
    """取该 crate 的 error 段尾（最多 3 条 × 200 字）。"""
    lines = [l for l in out.splitlines() if l.strip()]
    hits = [l for l in lines if l.startswith("error")]
    if not hits:
        hits = lines[-3:]
    return " | ".join(h[:200] for h in hits[-3:])


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--engine", required=True, help="引擎仓库路径")
    ap.add_argument("--retry-failed", action="store_true", help="重试上次 build-failed 的模组")
    args = ap.parse_args()
    engine = os.path.abspath(args.engine)
    if not os.path.exists(os.path.join(engine, "Cargo.toml")):
        print("[build_check] 引擎路径无效:", engine)
        return 1
    status = json.load(open(STATUS, encoding="utf-8"))
    mods = status.get("mods", {})
    if args.retry_failed:
        for rec in mods.values():
            if rec.get("state") == "build-failed":
                rec["state"] = "fetched"
                rec.pop("build_error", None)

    # 1. 应用 bundle
    bundle_mods = os.path.join(ROOT, "bundle", "mods")
    applied = []
    if os.path.isdir(bundle_mods):
        for mid in sorted(os.listdir(bundle_mods)):
            dest = os.path.join(engine, "extras", "mods", mid)
            if os.path.exists(dest):
                shutil.rmtree(dest)
            shutil.copytree(os.path.join(bundle_mods, mid), dest)
            applied.append(mid)
    wb = os.path.join(ROOT, "bundle", "wasm-builtins")
    for rel in ("Cargo.toml", os.path.join("src", "lib.rs")):
        src = os.path.join(wb, rel)
        dst = os.path.join(engine, "web", "wasm-builtins", rel)
        os.makedirs(os.path.dirname(dst), exist_ok=True)
        shutil.copyfile(src, dst)
    print(f"[build_check] 已应用 {len(applied)} 个模组 + wasm-builtins 到引擎树")

    # 2. 逐模组 wasm32 检查（cargo check 不链接，速度接近编译的一半）
    ok, fail = [], []
    for mid in applied:
        crate = mods[mid].get("crate_name")
        if not crate:
            fail.append(mid)
            continue
        code, out = run(["cargo", "check", "-j", "4", "-p", crate,
                         "--target", "wasm32-unknown-unknown",
                         "-Z", "build-std=std,panic_abort"], engine)
        if code == 0:
            mods[mid]["state"] = "built-ok"
            mods[mid].pop("build_error", None)
            ok.append(mid)
            print(f"[build_check] {mid}: OK")
        else:
            mods[mid]["state"] = "build-failed"
            mods[mid]["build_error"] = error_tail(out, crate)
            fail.append(mid)
            print(f"[build_check] {mid}: FAIL — {mods[mid]['build_error'][:160]}")
    json.dump(status, open(STATUS, "w", encoding="utf-8"), ensure_ascii=False, indent=1)

    # 3. 剪除失败项并重生成 bundle
    for mid in fail:
        for base in (os.path.join(engine, "extras", "mods"), os.path.join(ROOT, "bundle", "mods")):
            p = os.path.join(base, mid)
            if os.path.exists(p):
                shutil.rmtree(p)
    subprocess.run([sys.executable, os.path.join(ROOT, "tools", "gen_bundle.py")],
                   check=True, capture_output=True)
    # 重生成后的 wasm-builtins 同步回引擎树（剪除了失败项，引擎树不能残留引用）
    for rel in ("Cargo.toml", os.path.join("src", "lib.rs")):
        shutil.copyfile(os.path.join(wb, rel), os.path.join(engine, "web", "wasm-builtins", rel))

    # 4. 终检：剪除后的完整 wasm-builtins 表（rlib 整体类型检查）
    final_code, final_out = run(["cargo", "check", "-j", "4", "-p", "sunrise-web-builtins",
                                 "--target", "wasm32-unknown-unknown",
                                 "-Z", "build-std=std,panic_abort"], engine)
    final_ok = final_code == 0
    if not final_ok:
        print("[build_check] 终检失败:", error_tail(final_out, "sunrise-web-builtins")[:300])

    # 5. 报告
    now = datetime.now(timezone.utc).isoformat()
    rows = ["| 模组 | 版本 | side | 来源 | 结果 | 错误尾段 |", "|---|---|---|---|---|---|"]
    for mid in applied:
        rec = mods[mid]
        result = "OK" if mid in ok else "FAIL"
        rows.append(f"| {mid} | {rec.get('version','')} | {rec.get('side', rec.get('site',''))} "
                    f"| {rec.get('site')} | {result} | {(rec.get('build_error') or '')[:120]} |")
    report = (f"# AOT 构建报告（{now}）\n\n"
              f"- 引擎：{args.engine} @ {subprocess.run(['git', 'rev-parse', '--short', 'HEAD'], cwd=engine, capture_output=True, text=True).stdout.strip()}\n"
              f"- 通过 {len(ok)} / 失败 {len(fail)}；终检（-p sunrise-web-builtins）：{'PASS' if final_ok else 'FAIL'}\n\n"
              + "\n".join(rows) + "\n")
    open(os.path.join(ROOT, "bundle", "BUILD-REPORT.md"), "w", encoding="utf-8").write(report)
    json.dump(status, open(STATUS, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    print(f"[build_check] 完成：通过 {len(ok)} / 失败 {len(fail)} | 终检 {'PASS' if final_ok else 'FAIL'}")
    return 0 if final_ok else 3


if __name__ == "__main__":
    sys.exit(main())
