#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""把 bundle 应用到引擎树，批量 wasm32 编译检查，剪除失败项，产出构建报告。

用法：python3 tools/build_check.py --engine <引擎仓库路径> [--engine-ref wasm-port]
前提：引擎树已安装 nightly-2026-10-14 + rust-src + wasm32 目标，std 补丁已应用
（CI 里由 workflow 步骤完成；本地可用 web/setup-toolchain.sh）。

流程：
1. bundle/mods/* → 引擎 extras/mods/（workspace 的 "extras/mods/*" glob 自动纳管）
   bundle/wasm-builtins/{Cargo.toml,src/lib.rs} → 引擎 web/wasm-builtins/
2. 批量 `cargo check -p A -p B … --target wasm32`：一次调用带全部 crate，
   cargo 在共享 target 上并行编译（-j 4，std 与公共依赖只编译一次）。
   失败归属：error: could not compile `<crate>` 行收集失败集。批量失败
   但无法归属（workspace 级问题，如 crate 重名）→ 退回逐个检查兜底。
3. 失败项：从引擎树与 bundle 剪除，state=build-failed（带错误尾段）
4. 重跑 gen_bundle（只含通过项）→ 终检 `-p sunrise-web-builtins`；
   终检里点名的模组（单模组单独能过、合表炸的）再剪除并重试（最多 3 轮）。
5. bundle/BUILD-REPORT.md（诚实表格）
"""
from __future__ import annotations

import argparse
import json
import os
import re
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
                  "-C link-arg=--max-memory=4294967296 -C link-arg=--initial-memory=4294901760"),
}

CHECK = ["cargo", "check", "-j", "4",
         "--target", "wasm32-unknown-unknown", "-Z", "build-std=std,panic_abort"]


def run(cmd: list[str], cwd: str, timeout: int = 1500) -> tuple[int, str]:
    env = {**os.environ, **CI_ENV}
    p = subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, text=True, timeout=timeout)
    return p.returncode, (p.stdout or "") + (p.stderr or "")


def error_tail(out: str, crate: str) -> str:
    """取该 crate 的 error 段尾：error 行 + Caused by 链（含缩进续行，最多 12 段 × 220 字）。

    只抓 error 行会丢掉 Caused by（workspace 拒载类错误的真因全在链里），
    第十八轮三次全败都栽在这个盲区上。Caused by: 的下一行是缩进的具体原因
    （如 `No such file or directory`）——不以 error/Caused by: 开头，必须一并
    抓取，否则链条在"最关键的一层"前截断（CI b78ed75b 实锤）。
    """
    lines = [l for l in out.splitlines() if l.strip()]
    hits: list[str] = []
    capture = False
    for l in lines:
        if l.startswith("error") or l.startswith("Caused by:"):
            hits.append(l)
            capture = True  # Caused by 块内的缩进续行（编号层、底层原因）全抓
        elif capture and l.startswith(" "):
            hits.append(l)
        else:
            capture = False
    if not hits:
        hits = lines[-3:]
    return " | ".join(h.strip()[:220] for h in hits[-12:])


def failed_crates_from(out: str) -> set[str]:
    return set(re.findall(r"error: could not compile `([\w-]+)`", out))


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

    ok: list[str] = []
    fail: list[str] = []          # (mid → build_error 已写入 mods[mid])
    crate_to_mid: dict[str, str] = {}

    def mark(mid: str, good: bool, err: str = ""):
        if good:
            mods[mid]["state"] = "built-ok"
            mods[mid].pop("build_error", None)
            ok.append(mid)
            print(f"[build_check] {mid}: OK", flush=True)
        else:
            mods[mid]["state"] = "build-failed"
            mods[mid]["build_error"] = err
            fail.append(mid)
            print(f"[build_check] {mid}: FAIL — {err[:160]}", flush=True)

    # 2. 批量检查
    no_crate = [mid for mid in applied if not mods[mid].get("crate_name")]
    for mid in no_crate:
        mark(mid, False, "bundle 清单缺 crate_name（Cargo.toml 缺失或不可解析）")
    for mid in applied:
        c = mods[mid].get("crate_name")
        if c in crate_to_mid and c:
            mark(mid, False, f"crate 名与 {crate_to_mid[c]} 冲突（package.name 重复）")
        elif c:
            crate_to_mid[c] = mid
    batch_list = [c for c in crate_to_mid if c not in
                  {mods[mid]["crate_name"] for mid in fail}]

    uncertain: list[str] = []
    first_out = ""
    if batch_list:
        cmd = list(CHECK)
        for c in batch_list:
            cmd += ["-p", c]
        code, out = run(cmd, engine, timeout=7200)
        first_out = out
        bad = failed_crates_from(out)
        print(f"[build_check] 批量检查 exit={code} 失败 crate {len(bad)} 个")
        for c in batch_list:
            mid = crate_to_mid[c]
            if c in bad:
                mark(mid, False, error_tail(out, c))
            else:
                uncertain.append(mid)
        if code != 0 and not bad:
            # workspace 级失败且无法归属：全部退回逐个检查
            print("[build_check] 无法归属，退回逐个检查")
            uncertain = list(crate_to_mid.values())
    # uncertain 里是「没被点名」的模组：批量 exit=0 时它们全部通过；
    # exit!=0 时可能有模组因依赖失败而没被编译到——逐个复核（通常很少）。
    if code != 0 and batch_list:
        for mid in uncertain:
            crate = mods[mid]["crate_name"]
            c2, o2 = run(["cargo", "check", "-j", "4", "-p", crate,
                          "--target", "wasm32-unknown-unknown",
                          "-Z", "build-std=std,panic_abort"], engine, timeout=1500)
            mark(mid, c2 == 0, error_tail(o2, crate))
    else:
        for mid in uncertain:
            mark(mid, True)
    json.dump(status, open(STATUS, "w", encoding="utf-8"), ensure_ascii=False, indent=1)

    # 3. 剪除失败项并重生成 bundle（两轮：批量点名 + 终检再点名）
    #    SR_R18g 级联剪除：被剪模组若是模组间依赖提供者（creature 等），
    #    消费者 bundle/mods/<dir>/Cargo.toml 里注入的 path 会指向已删除的
    #    目录 → workspace 整图拒载（终检挂在 sunrise-game manifest 加载的
    #    根因，本地 extras/mods/stellarsky 复现实锤）。按 intermod_dep_dirs
    #    反向索引 BFS 连剪全部下游消费者。
    def prune(mid_list: list[str]):
        dependents: dict[str, list[str]] = {}
        for mid, rec in mods.items():
            for dep_dir in rec.get("intermod_dep_dirs", []) or []:
                dependents.setdefault(dep_dir, []).append(mid)
        doomed_reason: dict[str, str] = {m: "" for m in mid_list}
        stack = list(mid_list)
        while stack:
            cur = stack.pop()
            for dep_mid in dependents.get(cur, []):
                if dep_mid not in doomed_reason:
                    doomed_reason[dep_mid] = f"依赖的模组 {cur} 被剪除，级联移出集成集"
                    stack.append(dep_mid)
                    print(f"[build_check] 级联剪除 {dep_mid}（依赖被剪的 {cur}）")
        for mid, reason in sorted(doomed_reason.items()):
            if mid not in mods:
                continue
            if mods[mid].get("state") == "built-ok":
                mods[mid]["state"] = "build-failed"
                mods[mid]["build_error"] = reason
            for base in (os.path.join(engine, "extras", "mods"), os.path.join(ROOT, "bundle", "mods")):
                p = os.path.join(base, mid)
                if os.path.exists(p):
                    shutil.rmtree(p)

    def regen_and_sync():
        subprocess.run([sys.executable, os.path.join(ROOT, "tools", "gen_bundle.py")],
                       check=True, capture_output=True)
        for rel in ("Cargo.toml", os.path.join("src", "lib.rs")):
            shutil.copyfile(os.path.join(wb, rel), os.path.join(engine, "web", "wasm-builtins", rel))
        # SR_R18g: regen 后 bundle/mods/* 可能新增目录（去重席位变化）——
        # 引擎树 extras/mods/ 必须同步，否则 wasm-builtins 表引用断链，
        # workspace 整图拒载（终检 dependency accelerateddecay 根因）。
        # 只增不删：引擎树里已应用但 bundle 已剪除的目录由 prune 负责删。
        synced = 0
        if os.path.isdir(bundle_mods):
            for mid in sorted(os.listdir(bundle_mods)):
                dest = os.path.join(engine, "extras", "mods", mid)
                if not os.path.exists(dest):
                    shutil.copytree(os.path.join(bundle_mods, mid), dest)
                    synced += 1
        if synced:
            print(f"[build_check] regen 同步新增 {synced} 个模组到引擎树")

    prune(fail)
    regen_and_sync()

    # 4. 终检：剪除后的完整 wasm-builtins 表（rlib 整体类型检查）。
    #    单独能过、合表炸的模组（hooks 签名不符等）在这里点名，再剪再试。
    final_ok = False
    for rnd in range(3):
        fc, fo = run(["cargo", "check", "-j", "4", "-p", "sunrise-web-builtins",
                      "--target", "wasm32-unknown-unknown",
                      "-Z", "build-std=std,panic_abort"], engine, timeout=3600)
        if fc == 0:
            final_ok = True
            break
        bad = failed_crates_from(fo)
        bad_mods = [crate_to_mid[c] for c in bad if c in crate_to_mid
                    and mods[crate_to_mid[c]].get("state") == "built-ok"]
        if not bad_mods:
            print("[build_check] 终检失败且无法继续归属:", error_tail(fo, "sunrise-web-builtins")[:300])
            break
        for mid in bad_mods:
            mark(mid, False, "单独编译通过但并入 wasm-builtins 表失败: " + error_tail(fo, mods[mid]["crate_name"]))
        prune(bad_mods)
        regen_and_sync()
    if final_ok:
        print("[build_check] 终检 PASS")
    json.dump(status, open(STATUS, "w", encoding="utf-8"), ensure_ascii=False, indent=1)

    # 5. 报告（原始 cargo 输出落盘——error_tail 是压缩视图，调试需要全量现场）
    raw_log = os.path.join(ROOT, "bundle", "BUILD-CARGO-LOG.txt")
    with open(raw_log, "w", encoding="utf-8") as f:
        if first_out or fo:
            f.write("=== 批量检查（第一轮，全部候选）===\n" + first_out)
            f.write("\n\n=== 终检（-p sunrise-web-builtins 最后一轮）===\n" + fo)
    now = datetime.now(timezone.utc).isoformat()
    rows = ["| 模组 | 版本 | side | 来源 | 结果 | 错误尾段 |", "|---|---|---|---|---|---|"]
    for mid in applied:
        rec = mods[mid]
        result = "OK" if mid in ok else "FAIL"
        rows.append(f"| {mid} | {rec.get('version','')} | {rec.get('side', rec.get('site',''))} "
                    f"| {rec.get('site')} | {result} | {(rec.get('build_error') or '')[:120]} |")
    engine_rev = subprocess.run(["git", "rev-parse", "--short", "HEAD"], cwd=engine,
                                capture_output=True, text=True).stdout.strip()
    report = (f"# AOT 构建报告（{now}）\n\n"
              f"- 引擎：{args.engine} @ {engine_rev}\n"
              f"- 通过 {len(ok)} / 失败 {len(fail)}；终检（-p sunrise-web-builtins）：{'PASS' if final_ok else 'FAIL'}\n\n"
              + "\n".join(rows) + "\n")
    open(os.path.join(ROOT, "bundle", "BUILD-REPORT.md"), "w", encoding="utf-8").write(report)
    json.dump(status, open(STATUS, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    print(f"[build_check] 完成：通过 {len(ok)} / 失败 {len(fail)} | 终检 {'PASS' if final_ok else 'FAIL'}")
    return 0 if final_ok else 3


if __name__ == "__main__":
    sys.exit(main())
