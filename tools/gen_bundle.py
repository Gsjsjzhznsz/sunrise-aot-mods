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

    SR_R18g extern crate 名规则（CI b78ed75b 实锤）：path 依赖键 ≠ package
    名即 rename，extern 名 = 键名；键 == package 名时 extern 名 = lib 名。
    引擎 sunrise-mod-api 的 [lib] name = "mod_api"，两站 1607 处源码全部
    `use mod_api::…`——所以 SDK API 依赖必须统一写成
    `sunrise-mod-api = { path = … }`（键==package 名，无 rename，extern 名
    落在 lib 名 mod_api）。旧写法给 horizon 键加 package rename 后 extern
    名变 horizon_mod_api，horizon 站全量 unresolved import mod_api。
    runtime 依赖同理：仅键 ≠ sunrise-mod-runtime 时才带 package rename
    （learnordie 源码 use horizon_mod_runtime，键保留才 rename 到它）。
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
            if "mod-runtime" in p:
                inner = 'path = "%s"' % CANON_RT
                if key != "sunrise-mod-runtime":
                    inner = 'package = "sunrise-mod-runtime", %s' % inner
                hit[0] += 1
                return "%s = { %s }" % (key, inner)
            if "mod-api" in p:
                # 键统一 sunrise-mod-api（==package 名，无 rename）→ extern = lib 名 mod_api
                inner = 'path = "%s"' % CANON
                if extras:
                    inner += ", " + ", ".join(extras)
                hit[0] += 1
                return "sunrise-mod-api = { %s }" % inner
            # 其余未知 SDK crate：不猜映射，保持原样（该模组随后会诚实 gen/编译失败），
            # 但路径必须存在——不存在时 workspace 直接拒载，所以这里统一指到 api
            # 目录之外的占位是不可能的：改为明确报错路径让错误可读。
            inner = 'path = "%s"' % pm.group(1)
            hit[0] += 1
            return "%s = { %s }" % (key, inner)
        # 无 path 的 SDK 键（registry 版依赖）——同样按键语义归一
        if "mod-runtime" in key:
            inner = 'path = "%s"' % CANON_RT
            if key != "sunrise-mod-runtime":
                inner = 'package = "sunrise-mod-runtime", %s' % inner
            hit[0] += 1
            return "%s = { %s }" % (key, inner)
        inner = 'path = "%s"' % CANON
        if extras:
            inner += ", " + ", ".join(extras)
        hit[0] += 1
        return "sunrise-mod-api = { %s }" % inner

    out = re.sub(
        r"(sunrise-mod-api|horizon-mod-api|mod-api|mod_api|horizon-mod-runtime|sunrise-mod-runtime)\s*=\s*\{[^}]*\}",
        repl,
        text,
    )
    return out, hit[0] > 0


def inject_intermod_deps(cargo_text: str, meta: dict, index: dict) -> tuple[str, list[str]]:
    """SR_R18g：清单 [dependencies] 里的模组间依赖注入为 bundle 内 path 依赖。

    机制（Sunrise 模组书「Dependencies between mods」）：模组间依赖不写进
    Cargo.toml——SDK 构建器读 sunrise-mod.toml [dependencies]，构建时向
    Cargo.toml 注入指向依赖模组 root crate 的 path 依赖（alias = 清单键）。
    集成管线以前没做这一步 → 27 个 `use creature::…`、3 个 `use pluto_lib::…`
    模组全部 cannot find crate（CI b78ed75b 实锤）。

    注入形式 `<清单键> = { package = "<依赖模组 package 名>", path = … }`：
    键 ≠ package 名即 rename → extern 名 = 清单键，与 SDK 构建器的 alias
    语义一致（creature 模组的 lib 名 mod_creature ≠ 依赖键 creature，必须
    rename）。version/reason/url 约束丢弃（workspace 内一律本地实现），
    features 保留。未收录进 bundle 的依赖键保留原样——编译期诚实暴露。
    返回 (新文本, 注入的依赖键列表)。
    """
    deps = meta.get("dependencies") or {}
    if not isinstance(deps, dict):
        return cargo_text, []
    m = re.search(r"\[dependencies\]\s*\n", cargo_text)
    if not m:
        return cargo_text, []
    inject = []
    for dep_id, spec in deps.items():
        if dep_id in ("sunrise-mod-api", "horizon-mod-api", "mod-api", "mod_api",
                      "sunrise-mod-runtime", "horizon-mod-runtime", "mod_runtime"):
            continue  # SDK 依赖已由 rewrite_cargo_toml 归一
        rec = index.get(dep_id)
        if not rec:
            continue  # 未收录（crates.io 依赖或缺失模组）：不动，编译期诚实判断
        inject.append((dep_id, rec[0], rec[1]))
    if not inject:
        return cargo_text, []
    lines = ["# SR_R18g 模组间依赖（清单 [dependencies] → bundle 内 path 注入，键=alias）"]
    for dep_id, pkg, dir_ in inject:
        spec = deps.get(dep_id) or {}
        features = spec.get("features") if isinstance(spec, dict) else None
        extras = ""
        if features:
            fl = ", ".join('"%s"' % f for f in features)
            extras = ", features = [%s]" % fl
        lines.append('%s = { package = "%s", path = "../../../extras/mods/%s"%s }' % (dep_id, pkg, dir_, extras))
    insert_at = m.end()
    nxt = re.search(r"\n\[", cargo_text[insert_at:])
    end = insert_at + nxt.start() + 1 if nxt else len(cargo_text)
    block = "\n".join(lines) + "\n"
    return cargo_text[:end] + block + cargo_text[end:], [d[0] for d in inject]

def main() -> int:
    status = json.load(open(STATUS, encoding="utf-8"))
    mods = status.get("mods", {})
    retry = "--retry-failed" in sys.argv
    entries = []
    if os.path.isdir(BUNDLE):
        # SR_R18g: BUILD-REPORT.md / BUILD-CARGO-LOG.txt 是 build_check 的产物，
        # 重生成时必须保留（曾因 rmtree 全删导致取证文件丢失）。
        keep = {}
        for f in ("BUILD-REPORT.md", "BUILD-CARGO-LOG.txt"):
            p = os.path.join(BUNDLE, f)
            if os.path.exists(p):
                keep[f] = open(p, "rb").read()
        shutil.rmtree(BUNDLE)
        os.makedirs(os.path.join(BUNDLE, "wasm-builtins", "src"))
        for f, blob in keep.items():
            open(os.path.join(BUNDLE, f), "wb").write(blob)

    # SR_R18: 两站同模组的 package.name 会撞车（appleskin vs appleskin_hzn 都叫
    # mod-appleskin）——workspace 成员重名 = duplicate key，毒死整个 cargo 图，
    # 363 个模组全军覆没（2026-12-08 首次批量跑实锤）。按包名去重，站点优先
    # sunrise（SDK 直连 sunrise-mod-api，少一层 alias shim）。
    SITE_PRIO = {"sunrise": 0, "horizon": 1}
    CORE_RESERVE = {"sunrise_inventory", "jei", "sunrise_video_plus"}
    CORE_RESERVE_DIRS = {"inventory", "jei", "video-plus", "controllers"}
    seen_crate: dict[str, str] = {}
    seen_modid: dict[str, str] = {}
    survivors: list[dict] = []
    dep_index: dict[str, tuple[str, str]] = {}  # 模组 id → (package.name, 目录名)

    def gen_order(item):
        mid, rec = item
        return (SITE_PRIO.get(rec.get("site", "sunrise"), 2), mid)

    for mid, rec in sorted(mods.items(), key=gen_order):
        # 现存 mods/<id> 目录即处理对象；disabled 跳过；build-failed 剔除
        # （wasm32 检查失败的模组不进 bundle，除非 --retry-failed 重试）。
        if rec.get("state") == "build-failed" and not retry:
            # SR_R18g: build-failed 仍占用 crate 名与模组 id 的去重席位——
            # 撞名对手（两站同模组）不能因对手被剪而"复活"进 bundle：regen
            # 后表里新增依赖、引擎树却没有目录，workspace 整图拒载（CI
            # 终检 dependency accelerateddecay 断链的根因）。
            cargo = os.path.join(ROOT, "mods", mid, "Cargo.toml")
            crate = find_crate_name(os.path.join(ROOT, "mods", mid)) if os.path.exists(cargo) else None
            manifest_path = find_manifest(os.path.join(ROOT, "mods", mid))
            if crate:
                seen_crate.setdefault(crate, f"{mid}（build-failed 占位）")
            if manifest_path:
                try:
                    _m = tomllib.load(open(manifest_path, "rb"))
                    seen_modid.setdefault(str(_m.get("id") or mid), mid)
                except Exception:
                    pass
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
        # SR_R18g Pass A：仅判定与建索引，文件生成在 Pass B（index 需全量收集后
        # 才能注入模组间依赖——依赖目标可能在本模组之后才被判定）。
        survivors.append({"mid": mid, "mod_dir": mod_dir, "crate": crate,
                          "hooks": hooks, "meta": meta, "site": site, "rec": rec,
                          "mod_id": mod_id})
        dep_index[str(meta.get("id") or mid)] = (crate, mid)

    # Pass B：集成副本生成 + SDK 依赖归一 + 模组间依赖注入
    for s in survivors:
        mid, mod_dir, site, rec = s["mid"], s["mod_dir"], s["site"], s["rec"]
        crate, hooks, meta = s["crate"], s["hooks"], s["meta"]
        mod_id = s["mod_id"]

        # 集成副本
        dest = os.path.join(BUNDLE, "mods", mid)
        shutil.copytree(mod_dir, dest, ignore=shutil.ignore_patterns("page", "*.sigstore.json", "mod.wasm"))
        # SR_R24: Horizon 站模组使用 #[mod_api::horizon_mod] / #[horizon_mod_api::horizon_mod]，
        # 归一为 sunrise-mod-api 的 #[mod_api::sunrise_mod]，解锁批量 E0433 失败。
        src_dir = os.path.join(dest, "src")
        if os.path.isdir(src_dir):
            for _root, _dirs, _files in os.walk(src_dir):
                for _fn in _files:
                    if not _fn.endswith(".rs"):
                        continue
                    _fp = os.path.join(_root, _fn)
                    try:
                        _txt = open(_fp, encoding="utf-8").read()
                        _new = re.sub(r"#\[(?:mod_api|horizon_mod_api)::horizon_mod\]", "#[mod_api::sunrise_mod]", _txt)
                        _new = re.sub(r"#\[(?:mod_api|horizon_mod_api)::horizon_part\]", "#[mod_api::sunrise_part]", _new)
                        _new = _new.replace("horizon_mod_api::", "mod_api::")
                        if _new != _txt:
                            open(_fp, "w", encoding="utf-8").write(_new)
                    except Exception:
                        pass
        # SR_R18g: 剥模组自带 Cargo.lock——workspace 只认顶层 lock；成员 lock 无
        # checksum 的 registry 条目会触发 cargo "failed to find X in path source"
        # 内部错误（本地空缓存复现；CI 有缓存侥幸掩盖）。原样保留 Cargo.lock 的
        # 设计只对独立 SDK 工程有效。
        lock = os.path.join(dest, "Cargo.lock")
        if os.path.exists(lock):
            os.remove(lock)
        # 重写 Cargo.toml（SDK 依赖归一）
        cargo_path = os.path.join(dest, "Cargo.toml")
        cargo_text = open(cargo_path, encoding="utf-8").read()
        cargo_new, hit = rewrite_cargo_toml(cargo_text, site)
        if not hit:
            rec["state"] = "gen-failed"
            rec["error"] = "Cargo.toml 未找到 SDK API path 依赖行"
            shutil.rmtree(dest)
            continue
        # SR_R18g：清单 [dependencies] 里的模组间依赖（creature/pluto_lib 等）
        # 注入为 bundle 内 path 依赖（alias = 清单键，与 SDK 构建器语义一致）。
        # intermod_dep_dirs 记录目标目录名——build_check 级联剪除要用：剪掉
        # 依赖提供者时必须连消费者一起剪，否则注入 path 断链毒死 workspace
        # （终检 sunrise-game manifest 拒载的根因）。
        cargo_new, injected = inject_intermod_deps(cargo_new, meta, dep_index)
        if injected:
            rec["intermod_deps"] = [d[0] for d in injected]
            rec["intermod_dep_dirs"] = [d[2] for d in injected]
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
