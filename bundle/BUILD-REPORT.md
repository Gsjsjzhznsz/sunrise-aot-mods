# AOT 构建报告（2026-12-08T00:47:02.701699+00:00）

- 引擎：/home/runner/work/sunrise-aot-mods/sunrise-aot-mods/engine @ ee1e6d0e
- 通过 2 / 失败 2；终检（-p sunrise-web-builtins）：PASS

| 模组 | 版本 | side | 来源 | 结果 | 错误尾段 |
|---|---|---|---|---|---|
| appleskin | appleskin/v0.3.6 | sunrise | sunrise | OK |  |
| armor-hud | armorhud/v0.5.5 | sunrise | sunrise | OK |  |
| villagefolk | v1.0.4 | sunrise | sunrise | FAIL | error[E0599]: no method named `world_data_files` found for mutable reference `&mut dyn ServerHost` in the current scope  |
| zoom | 3.0.3 | horizon | horizon | FAIL | error[E0308]: mismatched types | error[E0308]: mismatched types | error: could not compile `mod-zoom` (lib) due to 11 pr |
