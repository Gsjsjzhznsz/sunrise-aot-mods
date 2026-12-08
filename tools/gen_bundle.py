#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""由 mods/<id>/ 生成引擎集成包 bundle/。

产物（全部可审计、可 diff）：
- bundle/mods/<id>/            集成就绪的模组副本：
    · sunrise-mod.toml         重新生成的干净清单（builtin = true；剔除 [native]/[wasm]/api 等桌面加载器字段）
    · Cargo.toml               SDK path 依赖改写为引擎仓库路径（extras/mods/<id> → crates/sunrise-mod-api）
    · src/ assets/ Cargo.lock  原样保留
- bundle/wasm-builtins/Cargo.toml   替换引擎 web/wasm-builtins/Cargo.toml（加 AOT 依赖）
- bundle/wasm-builtins/lib.rs       替换引擎 web/wasm-builtins/src/lib.rs（BUILTINS 表）
- bundle/shell-native-mods-additions.js   gh-pages main.js 的 NATIVE_MOD_MANIFESTS 追加项
- bundle/mods-manifest.json         机器可读集成清单
"""
from __future__ import annotations
import json
import os
import re
import shutil
import sys
import tomllib
from datetime import datetime, timezone

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
BUNDLE = os.path.join(ROOT, "bundle")
STATUS = os.path.join(ROOT, "status.json")

CORE_MODS = [  # 引擎自带的三个 web 内置（保持不变，始终在前）
    ("sunrise_inventory", "sunrise_inventory", "mod_hooks"),
    ("jei", "jei", "mod_hooks"),
    ("sunrise_video_plus", "sunrise_video_plus", "mod_hooks"),
]

KNOWN_FIELDS = ["id", "name", "version", "description", "authors", "license",
                "license_url", "credits", "homepage", "issues", "side",
                "capabilities", "dependencies", "default_enabled"]


def find_manifest(mod_dir: str) -> str | None:
    for name in ("sunrise-mod.toml", "horizon-mod.toml"):
        p = os.path.join(mod_dir, name)
        if os.path.exists(p):
            return p
    return None


def find_crate_name(mod_dir: str) -> str | None:
    cargo = os.path.join(mod_dir, "Cargo.toml")
    if not os.path.exists(cargo):
        return None
    data = tomllib.load(open(cargo, "rb"))
    return data.get("package", {}).get("name")


def find_hooks_export(mod_dir: str) -> str | None:
    """`hooks()` 由 SDK 宏在编译期生成（`#[mod_api::sunrise_mod]` / `#[mod_api::horizon_mod]`
    在 impl Hooks 处展开出 `pub fn hooks()`），源码文本里看不到——检测宏使用痕迹。
    引擎自带模组不用宏，手写 `pub fn mod_hooks()`。"""
    src_root = os.path.join(mod_dir, "src")
    has_macro = has_mod_hooks = False
    for root, _dirs, files in os.walk(src_root):
        for f in files:
            if not f.endswith(".rs"):
                continue
            text = open(os.path.join(root, f), encoding="utf-8", errors="replace").read()
            if re.search(r'#\[\w*::?(?:sunrise_mod|horizon_mod)\]', text):
                has_macro = True
            if re.search(r'pub\s+fn\s+mod_hooks\s*\(\s*\)\s*->\s*Box<dyn', text):
                has_mod_hooks = True
    if has_macro:
        return "hooks"
    if has_mod_hooks:
        return "mod_hooks"
    return None


def gen_manifest_toml(mid: str, meta: dict) -> str:
    """干净清单：Manifest::parse 可读（deny_unknown_fields），无 [native]/[wasm]。"""
    lines = [f'id = "{mid}"']
    for key in ("name", "version", "description", "license", "credits", "homepage"):
        v = meta.get(key)
        if v in (None, ""):
            continue
        if key == "version":
            v = str(v).lstrip("v")
        if isinstance(v, str) and ("\n" in v or '"' in v):
            lines.append(f'{key} = """{v}"""')
        else:
            lines.append(f'{key} = "{v}"')
    authors = meta.get("authors") or []
    if authors:
        esc = ", ".join('"' + a.replace('"', "") + '"' for a in authors[:6])
        lines.append(f"authors = [{esc}]")
    lines.append(f'side = "{meta.get("side", "both")}"')
    lines.append("builtin = true")
    lines.append("default_enabled = false")
    return "\n".join(lines) + "\n"


def rewrite_cargo_toml(text: str, site: str) -> tuple[str, bool]:
    """SDK path 依赖（主依赖与 dev 依赖都算）改写为引擎仓库相对路径。

    关键约束：同一依赖键（sunrise-mod-api）在 [dependencies] 与
    [dev-dependencies] 里必须解析到同一个 canonical path——否则 cargo 直接
    "has different source paths depending on the build target" 拒载整个
    workspace（lete114_chop_pop 首个批量跑全败的根因）。SDK 旧路径
    `.sunrise/sdk/api/crates/sunrise-mod-api` 也一并归一。
    Horizon 键名语义：extern crate 名取决于依赖键——`use mod_api::...` 要求
    键为 `mod-api`，crate 用 package = "sunrise-mod-api" 指名。
    返回 (改写后文本, 是否命中)。
    """
    CANON = "../../../crates/sunrise-mod-api"
    CANON_RT = "../../../crates/sunrise-mod-runtime"
    hit = [0]

    def repl(m: "re.Match") -> str:
        key, block = m.group(1), m.group(0)
        # SR_R18b: 任意 SDK 旧路径按 crate 名归一（horizon-mod-runtime 也有
        # 模组引用；键名保留 → extern crate 名不变，package 指到引擎侧同源物）
        # 保留 features / default-features / optional 等（去 path 与 package 键）
        extras = []
        for part in block[block.find("{") + 1 : block.rfind("}")].split(","):
            part = part.strip()
            if not part or part.startswith(("path", "package")):
                continue
            extras.append(part)
        pm = re.search(r'path\s*=\s*"([^"]*)"', block)
        if pm and ("/sdk/api/crates/" in pm.group(1) or "/.horizon/" in pm.group(1) or "/.sunrise/" in pm.group(1)):
            p = pm.group(1)
            if "mod-api" in p:
                inner = 'path = "%s"' % CANON
                if site == "horizon" and key != "mod-api":
                    inner = 'package = "sunrise-mod-api", %s' % inner
                if extras:
                    inner += ", " + ", ".join(extras)
                hit[0] += 1
                return "%s = { %s }" % (key, inner)
            if "mod-runtime" in p:
                inner = 'package = "sunrise-mod-runtime", path = "%s"' % CANON_RT
                hit[0] += 1
                return "%s = { %s }" % (key, inner)
            # 其余未知 SDK crate：不猜映射，保持原样（该模组随后会诚实 gen/编译失败），
            # 但路径必须存在——不存在时 workspace 直接拒载，所以这里统一指到 api
            # 目录之外的占位是不可能的：改为明确报错路径让错误可读。
            inner = 'path = "%s"' % pm.group(1)
            hit[0] += 1
            return "%s = { %s }" % (key, inner)
        if site == "horizon" and key != "mod-api":
            # 依赖键统一 mod-api + package 指名（含 dev-dependencies 同键）
            inner = 'package = "sunrise-mod-api", path = "%s"' % CANON
            if extras:
                inner += ", " + ", ".join(extras)
            hit[0] += 1
            return "mod-api = { %s }" % inner
        inner = 'path = "%s"' % CANON
        if extras:
            inner += ", " + ", ".join(extras)
        hit[0] += 1
        return "%s = { %s }" % (key, inner)

    out = re.sub(
        r"(sunrise-mod-api|horizon-mod-api|mod-api|horizon-mod-runtime|sunrise-mod-runtime)\s*=\s*\{[^}]*\}",
        repl,
        text,
    )
    return out, hit[0] > 0

def main() -> int:
    status = json.load(open(STATUS, encoding="utf-8"))
    mods = status.get("mods", {})
    retry = "--retry-failed" in sys.argv
    entries = []
    if os.path.isdir(BUNDLE):
        shutil.rmtree(BUNDLE)
    os.makedirs(os.path.join(BUNDLE, "wasm-builtins", "src"))

    # SR_R18: 两站同模组的 package.name 会撞车（appleskin vs appleskin_hzn 都叫
    # mod-appleskin）——workspace 成员重名 = duplicate key，毒死整个 cargo 图，
    # 363 个模组全军覆没（2026-12-08 首次批量跑实锤）。按包名去重，站点优先
    # sunrise（SDK 直连 sunrise-mod-api，少一层 alias shim）。
    SITE_PRIO = {"sunrise": 0, "horizon": 1}
    CORE_RESERVE = {"sunrise_inventory", "jei", "sunrise_video_plus"}
    CORE_RESERVE_DIRS = {"inventory", "jei", "video-plus", "controllers"}
    seen_crate: dict[str, str] = {}
    seen_modid: dict[str, str] = {}

    def gen_order(item):
        mid, rec = item
        return (SITE_PRIO.get(rec.get("site", "sunrise"), 2), mid)

    for mid, rec in sorted(mods.items(), key=gen_order):
        # 现存 mods/<id> 目录即处理对象；disabled 跳过；build-failed 剔除
        # （wasm32 检查失败的模组不进 bundle，除非 --retry-failed 重试）。
        if rec.get("state") == "build-failed" and not retry:
            continue
        if not os.path.isdir(os.path.join(ROOT, "mods", mid)):
            continue
        if rec.get("state") in ("disabled",):
            continue
        mod_dir = os.path.join(ROOT, "mods", mid)
        manifest_path = find_manifest(mod_dir)
        crate = find_crate_name(mod_dir)
        hooks = find_hooks_export(mod_dir)
        site = rec.get("site", "sunrise")
        rec.update({"crate_name": crate, "hooks_export": hooks, "manifest_source": os.path.basename(manifest_path or "")})
        if not manifest_path or not crate:
            rec["state"] = "gen-failed"
            rec["error"] = "缺 sunrise-mod.toml/horizon-mod.toml 或 Cargo.toml"
            continue
        meta = tomllib.load(open(manifest_path, "rb"))
        if hooks is None:
            rec["state"] = "gen-failed"
            rec["error"] = "源码未导出 hooks()/mod_hooks()（SDK 宏缺失或版本不匹配）"
            continue
        # SR_R18: 包名去重（同 crate 已被更优先站点的模组占用 → 本条跳过）
        if crate in seen_crate:
            rec["state"] = "gen-failed"
            rec["error"] = f"package.name 与 {seen_crate[crate]} 重复（两站同模组，保留优先站点）"
            print(f"[gen_bundle] {mid} 跳过：{rec['error']}")
            continue
        mod_id = str(meta.get("id") or mid)
        if mod_id in seen_modid:
            rec["state"] = "gen-failed"
            rec["error"] = f"模组 id 与 {seen_modid[mod_id]} 重复（两站同模组，保留优先站点）"
            print(f"[gen_bundle] {mid} 跳过：{rec['error']}")
            continue
        # 引擎自带核心内置（wasm-builtins 的 core 三件 + controllers）不容抢占：
        # 上游注册表里也有同名模组（如 jei），装进 extras/mods/<同目录> 会覆盖
        # 引擎自带工程——身份校验失败/资产被换，全图遭殃。
        if mod_id in CORE_RESERVE or mid in CORE_RESERVE_DIRS:
            rec["state"] = "gen-failed"
            rec["error"] = f"与引擎核心内置撞名（id={mod_id}），跳过集成"
            print(f"[gen_bundle] {mid} 跳过：{rec['error']}")
            continue
        seen_crate[crate] = mid
        seen_modid[mod_id] = mid

        # 集成副本
        dest = os.path.join(BUNDLE, "mods", mid)
        shutil.copytree(mod_dir, dest, ignore=shutil.ignore_patterns("page", "*.sigstore.json", "mod.wasm"))
        # 重写 Cargo.toml
        cargo_path = os.path.join(dest, "Cargo.toml")
        cargo_text = open(cargo_path, encoding="utf-8").read()
        cargo_new, hit = rewrite_cargo_toml(cargo_text, site)
        if not hit:
            rec["state"] = "gen-failed"
            rec["error"] = "Cargo.toml 未找到 SDK API path 依赖行"
            shutil.rmtree(dest)
            continue
        # SR_R18b: 剥 [workspace] 表——SDK 独立工程自declare workspace root，
        # 进引擎 workspace 当成员会 "multiple workspace roots" 全图拒载。
        # （行级剥离：members = [] 里的方括号会骗过段落正则。）
        _ws_lines, _skip = [], False
        for _l in cargo_new.split("\n"):
            if _l.strip() == "[workspace]":
                _skip = True
                continue
            if _skip and _l.startswith("["):
                _skip = False
            if not _skip:
                _ws_lines.append(_l)
        cargo_new = "\n".join(_ws_lines)
        open(cargo_path, "w", encoding="utf-8").write(cargo_new)
        # 干净清单（id 用模组自身清单里的 id，不是站点 slug）
        open(os.path.join(dest, "sunrise-mod.toml"), "w", encoding="utf-8").write(
            gen_manifest_toml(str(meta.get("id") or mid), meta))
        entries.append({
            "id": str(meta.get("id") or mid), "dir": mid, "crate": crate, "hooks": hooks, "site": site,
            "version": str(meta.get("version", "")), "side": meta.get("side", "both"),
            "source_url": rec.get("source_url"), "sha256": rec.get("sha256"),
        })
        rec["state"] = "gen-ok"
        print(f"[gen_bundle] {mid} ({crate}, {hooks}, side={meta.get('side')})")

    # wasm-builtins 生成
    deps = [
        '# `BuiltInMod`（经 sunrise-game 再导出）与装载机制。',
        'sunrise-mod-host = { path = "../../crates/sunrise-mod-host", default-features = false }',
        '# 引擎自带的 web 内置模组。',
        'sunrise-inventory = { path = "../../extras/mods/inventory" }',
        'jei = { path = "../../extras/mods/jei" }',
        'sunrise-video-plus = { path = "../../extras/mods/video-plus" }',
    ]
    rows = [
        '    BuiltInMod { manifest_toml: ::sunrise_inventory::MANIFEST_TOML, hooks: ::sunrise_inventory::mod_hooks },',
        '    BuiltInMod { manifest_toml: ::jei::MANIFEST_TOML, hooks: ::jei::mod_hooks },',
        '    BuiltInMod { manifest_toml: ::sunrise_video_plus::MANIFEST_TOML, hooks: ::sunrise_video_plus::mod_hooks },',
    ]
    for e in entries:
        dep = e["crate"]
        alias = dep.replace("-", "_")
        deps.append(f'{dep} = {{ path = "../../extras/mods/{e["dir"]}" }}')
        rows.append(f'    // AOT：{e["id"]} {e["version"]}（{e["site"]}）')
        rows.append(f'    BuiltInMod {{ manifest_toml: include_str!("../../../extras/mods/{e["dir"]}/sunrise-mod.toml"), '
                    f'hooks: ::{alias}::{e["hooks"]} }},')

    cargo = """[package]
name = "sunrise-web-builtins"
version = "0.1.0"
edition.workspace = true
license.workspace = true
rust-version.workspace = true
description = "Statically linked built-in mods for the wasm32 web client: AOT-compiled typed-API mods embedded in the browser binary"

[dependencies]
""" + "\n".join(deps) + """

# getrandom 的 wasm 后端特性统一（与 crates/sunrise-game 的 [target wasm32] 表同款）：
# 本 crate 直查（AOT CI 的终检）时全图没有 sunrise-game，getrandom 需要
# 在这里统一开 wasm_js，否则编译期就拒绝。
[target.'cfg(target_arch = "wasm32")'.dependencies]
getrandom-02 = { package = "getrandom", version = "0.2", features = ["js"] }
getrandom-03 = { package = "getrandom", version = "0.3", features = ["wasm_js"] }
getrandom-04 = { package = "getrandom", version = "0.4", features = ["wasm_js"] }

[lints]
workspace = true
"""
    open(os.path.join(BUNDLE, "wasm-builtins", "Cargo.toml"), "w", encoding="utf-8").write(cargo)

    lib = """//! 静态链接进 wasm32 客户端的内置模组表 —— 由 sunrise-aot-mods CI 生成。
//! 来源与版本：bundle/mods-manifest.json；抓取/构建状态：status.json。
//! 浏览器无动态加载器，"AOT = 模组源码预编译进 wasm 本体"。
use sunrise_mod_host::BuiltInMod;

pub static BUILTINS: &[BuiltInMod] = &[
""" + "\n".join(rows) + "\n];\n"
    os.makedirs(os.path.join(BUNDLE, "wasm-builtins", "src"), exist_ok=True)
    open(os.path.join(BUNDLE, "wasm-builtins", "src", "lib.rs"), "w", encoding="utf-8").write(lib)

    # 壳层追加项
    js_rows = []
    for e in entries:
        mod_dir = os.path.join(BUNDLE, "mods", e["dir"])
        toml_text = open(os.path.join(mod_dir, "sunrise-mod.toml"), encoding="utf-8").read()
        js_rows.append("        `\n" + toml_text + "`")
    js = ("// AOT 模组清单追加项（由 sunrise-aot-mods CI 生成）：粘贴进 gh-pages main.js 的\n"
          "// NATIVE_MOD_MANIFESTS 数组尾部，与 wasm 内嵌 BuiltInMod 逐字段一致。\n"
          "    " + ",\n".join(js_rows) + ",\n")
    open(os.path.join(BUNDLE, "shell-native-mods-additions.js"), "w", encoding="utf-8").write(js)

    doc = {
        "generated": datetime.now(timezone.utc).isoformat(),
        "core": [{"id": c[0], "hooks": c[2]} for c in CORE_MODS],
        "aot": entries,
        "count": len(entries),
    }
    json.dump(doc, open(os.path.join(BUNDLE, "mods-manifest.json"), "w", encoding="utf-8"),
              ensure_ascii=False, indent=1)
    json.dump(status, open(STATUS, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    print(f"[gen_bundle] 完成：{len(entries)} 个 AOT 模组进 bundle/，wasm-builtins + 壳层清单已生成")
    return 0


if __name__ == "__main__":
    sys.exit(main())
