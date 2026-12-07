# sunrise-aot-mods

Sunrise / Horizon 模组 **AOT 仓库**：通用 CI 从两个模组站批量抓取模组源码，逐个做 wasm32 编译检查，生成引擎集成包 `bundle/`，由 [Gsjsjzhznsz/horizon-26-3-web](https://github.com/Gsjsjzhznsz/horizon-26-3-web) 的 wasm-port CI 消费——模组源码预编译进 wasm 客户端本体（浏览器无动态加载器，"AOT = 编译期装模组"）。

## 数据后端（怎么找到模组源码）

| 站点 | 列表 | 源码 |
|---|---|---|
| playsunrise.net | 官方注册表 `sunrise-org.github.io/sunrise-mods/v2/index.json`（142 个项目，带 `repository` 字段） | 各源仓库 GitHub Release 的 `<slug>-<version>.smod`（zip：sunrise-mod.toml + Cargo.toml + src/ + assets/） |
| playhorizon.dev | `/mods` 列表页（307 个 slug）+ 详情页解析 | `dl.playhorizon.dev/mods/releases/<slug>-<ver>/<slug>-<ver>.hmod`（zip：horizon-mod.toml + Cargo.toml + src/ + assets/，另有 mod.wasm 供 Horizon 引擎动态加载，AOT 不用） |

两个发行包都**自带完整 Rust 源码**，且模组都用同一血统的 SDK 宏（`#[mod_api::sunrise_mod]` / `#[mod_api::horizon_mod]`）标记 `impl Hooks`——宏会生成 `pub fn hooks() -> Box<dyn mod_api::Hooks>`，这就是通用 AOT 包装的契约。

## 目录

```
mods.json                准入清单（id + site + enabled）
sites.json               两站后端快照（CI 生成）
status.json              每个 mod 的抓取/生成/构建状态（诚实记录，失败带错误尾段）
mods/<id>/               抓包解出的源码工程（原样保留，Cargo.toml 未改写）
bundle/                  引擎集成包（CI 生成 + 提交）
  mods/<id>/             集成就绪副本：干净 sunrise-mod.toml（builtin=true）+ 改写后的 Cargo.toml（SDK path → 引擎 crates/）
  wasm-builtins/Cargo.toml + src/lib.rs   替换引擎 web/wasm-builtins/
  shell-native-mods-additions.js          gh-pages main.js 的 NATIVE_MOD_MANIFESTS 追加项
  mods-manifest.json     机器可读集成清单
  BUILD-REPORT.md        最近一轮 wasm32 检查报告
tools/
  fetch_index.py         拉两站后端 → sites.json
  fetch_mods.py          按 mods.json 批量抓 .smod/.hmod → mods/（--site sunrise|horizon / --force）
  gen_bundle.py          生成 bundle/（识别 hooks()/mod_hooks() 出口，生成清单与依赖表）
  build_check.py         应用到引擎树逐模组 wasm32 检查，剪除失败项，出报告
```

## 引擎侧消费（wasm-port CI / 手动部署时）

1. `cp -r bundle/mods/* <engine>/extras/mods/`（引擎 workspace 的 `"extras/mods/*"` glob 自动纳管）
2. `cp bundle/wasm-builtins/Cargo.toml <engine>/web/wasm-builtins/Cargo.toml`
   `cp bundle/wasm-builtins/src/lib.rs <engine>/web/wasm-builtins/src/lib.rs`
3. 部署时把 `bundle/shell-native-mods-additions.js` 的条目追加进 gh-pages `main.js` 的 `NATIVE_MOD_MANIFESTS`（与 wasm 内嵌 BuiltInMod 逐字段一致）。

## 为什么能用引擎的 API 编译第三方模组

外部模组的 `Cargo.toml` 依赖 SDK 的 path 包（`.sunrise/sdk/api/crates/sunrise-mod-api` / `.horizon/sdk/api/crates/horizon-mod-api`，Horizon 的包名经 `package = "sunrise-mod-api"` 别名映射——两者 lib 名同为 `mod_api`）。`gen_bundle.py` 把该依赖改写到引擎仓库的 `crates/sunrise-mod-api`——与引擎本体**同一个 crate 身份**，`Box<dyn Hooks>` 类型统一，不出现双 ABI。内置通道（`sunrise_mod_host::BuiltInMod`）对清单的要求（`builtin = true`、`side`、`default_enabled`）由生成的干净 `sunrise-mod.toml` 满足。

## CI

`.github/workflows/aot.yml`：手动 dispatch（site / refresh_index / engine_ref）或每周一定时。fetch → build（引擎树 wasm32 逐模组 check，失败项自动剪除并记录）→ 提交本仓库。失败模组不会进 bundle——`status.json` 与 `BUILD-REPORT.md` 保留完整错误尾段。
