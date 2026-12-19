# Sunrise 26.3 WASM AOT 构建报告

- 更新时间：`2026-12-19T10:20:30.294813+00:00`
- Sunrise 引擎提交：`8be3979f6c5c`
- Release：`https://github.com/Gsjsjzhznsz/sunrise-aot-mods/releases/tag/wasm-aot-latest`
- 成功编译：**9** 个 | 失败/跳过：**310** 个

## 已编译 WASM AOT 模组（iOS / Android 移动端直跑）

| Slug | Mod ID | 版本 | `.smod` 大小 | `mod.wasm` | SHA-256 (前 12 位) |
| --- | --- | --- | ---: | ---: | --- |
| `fast_totem` | `fast_totem` | `1.0.0` | 2986.7 KiB | 11741.1 KiB | `bd47d128ed1a` |
| `gamma_utils_sunrise` | `gamma_utils_sunrise` | `0.1.0` | 2983.1 KiB | 11746.4 KiB | `e4ec3a89a740` |
| `holo_damage_indicator_sunrise` | `holo_damage_indicator_sunrise` | `0.1.1` | 3017.4 KiB | 11784.8 KiB | `1a4336c53362` |
| `lete114_chop_pop` | `lete114_chop_pop` | `0.1.2` | 3026.9 KiB | 11813.1 KiB | `3b868da5a8b1` |
| `lete114_leaf_pop` | `lete114_leaf_pop` | `0.1.4` | 3119.0 KiB | 11770.2 KiB | `2a5caf42f4d8` |
| `respect-my-trims` | `respectmytrims` | `0.5.6` | 2983.6 KiB | 11741.4 KiB | `f2ed137e16d0` |
| `sunrise_creative_editor` | `sunrise_creative_editor` | `1.1.1` | 3368.6 KiB | 12632.0 KiB | `5ea5ae5e7c78` |
| `sunrise_zoom` | `sunrise_zoom` | `0.1.1` | 2983.5 KiB | 11749.3 KiB | `edc8c6fe8996` |
| `villagefolk` | `villagefolk` | `1.0.4` | 2991.8 KiB | 11772.3 KiB | `5cd1933a56b1` |

## 未通过编译（前 60 条）

| Slug | 站点 | 状态 | 原因 |
| --- | --- | --- | --- |
| `accel_torch` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `mod-accel-torch` (l |
| `accelerated-decay` | `sunrise` | `failed` | error[E0432]: unresolved imports `mod_api::AttachmentDescriptor`, `mod_api::AttachmentKey` \| error[E0107]: struct takes 0 generic arguments |
| `accelerateddecay` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `accelerateddecay` ( |
| `accurate_placement` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `mod-accurate_placem |
| `actuallyadditions` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `actuallyadditions`  |
| `additional-lights` | `sunrise` | `failed` | error[E0432]: unresolved imports `mod_api::AnimateTickEvent`, `mod_api::DestroyProgressEvent`, `mod_api::SoundEventKey` \| error[E0432]: unr |
| `advplus` | `sunrise` | `failed` | error[E0599]: no method named `executes_client` found for struct `mod_api::Command` in the current scope \| error: rustc failed: exit status |
| `ae2` | `sunrise` | `failed` | error: the package 'mod-ae2' does not contain these features: mod-ae2/geckolib, mod-ae2/guideme, mod-ae2/jade, mod-ae2/jei, mod-ae2/machine_ |
| `ambientsounds` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `horizon-ambientsoun |
| `apothic_spawners` | `sunrise` | `failed` | error: the package 'mod-apothic_spawners' does not contain these features: mod-apothic_spawners/guideme, mod-apothic_spawners/jade, mod-apot |
| `appleskin` | `sunrise` | `failed` | error[E0432]: unresolved imports `mod_api::ClientTooltipComponent`, `mod_api::RegisterClientTooltipComponentFactoriesEvent`, `mod_api::Setti |
| `appleskin_hzn` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `mod-appleskin` (lib |
| `armor-hud` | `sunrise` | `failed` | error[E0432]: unresolved import `mod_api::SettingKey` \| error[E0432]: unresolved import `mod_api::client::widgets::ScreenWidget` \| error[E |
| `armor-statues` | `sunrise` | `failed` | error[E0432]: unresolved imports `mod_api::MenuScreen`, `mod_api::MenuScreenLayout`, `mod_api::MenuScreenOpen` \| error[E0432]: unresolved i |
| `armorstatues` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `mod-armorstatues` ( |
| `artifacts` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `artifacts` (lib) du |
| `auk` | `sunrise` | `failed` | error: mod-auk: declared mod dependency creature is not a Cargo dependency |
| `auto_fishing` | `sunrise` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `mod-autofishing` (l |
| `autologin` | `sunrise` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `mod-autologin` (lib |
| `avaritia` | `sunrise` | `failed` | error: mod-avaritia: declared mod dependency jei is not a Cargo dependency |
| `backpack` | `sunrise` | `failed` | error: the package 'mod-backpack' does not contain this feature: mod-backpack/guideme \| error: Cargo group build failed |
| `badwithernocookie` | `sunrise` | `failed` | error[E0432]: unresolved imports `mod_api::ClientCommandRegistration`, `mod_api::CommandRegistration` \| error[E0432]: unresolved imports `m |
| `bebpm` | `sunrise` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `mod-bebpm` (lib) du |
| `bellsandwhistles` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `horizon-bellsandwhi |
| `better-days` | `sunrise` | `failed` | error[E0432]: unresolved imports `mod_api::ConfigEvent`, `mod_api::ConfigSnapshot`, `mod_api::ConfigSpec`, `mod_api::SleepSkipNightEvent`, ` |
| `better-ping-display` | `sunrise` | `failed` | error[E0432]: unresolved imports `mod_api::ConfigSpec`, `mod_api::SettingKey` \| error[E0432]: unresolved imports `mod_api::GuiCanvas`, `mod |
| `better-than-mending` | `sunrise` | `failed` | error[E0599]: no method named `durability_to_repair_from_xp` found for struct `ItemResource` in the current scope \| error: rustc failed: ex |
| `better_inventory` | `sunrise` | `failed` | error[E0432]: unresolved import `mod_api::SettingKey` \| error[E0053]: method `setting_changed` has an incompatible type for trait \| error[ |
| `betterdays` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `mod-betterdays` (li |
| `betterdungeons` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `betterdungeons` (li |
| `bettermineshafts` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `bettermineshafts` ( |
| `betterthanmending` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `mod-betterthanmendi |
| `bhc` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `bhc` (lib) due to 1 |
| `bibliocraft` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `bibliocraft` (lib)  |
| `big_nukes_native` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `mod-big_nukes` (lib |
| `bigreactors` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `bigreactors` (lib)  |
| `blackbirds` | `sunrise` | `failed` | error: mod-blackbirds: declared mod dependency creature is not a Cargo dependency |
| `blazematica` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: couldn't read `blazematica/src/../assets/blazematica/lang/en_us.json`: No suc |
| `block-runner` | `sunrise` | `failed` | error[E0432]: unresolved imports `mod_api::ReloadContext`, `mod_api::SettingKey` \| error: rustc failed: exit status: 1 \| error: could not  |
| `blockrunner` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `mod-blockrunner` (l |
| `bloodmagic` | `sunrise` | `failed` | error: the package 'mod-bloodmagic' does not contain this feature: mod-bloodmagic/guideme \| error: Cargo group build failed |
| `botania` | `sunrise` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `botania` (lib) due  |
| `botanypots` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `botanypots` (lib) d |
| `bridging-mod` | `sunrise` | `failed` | error[E0432]: unresolved imports `mod_api::ConfigListener`, `mod_api::ConfigSpec`, `mod_api::SettingKey` \| error[E0432]: unresolved imports |
| `bridgingmod` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `bridgingmod` (lib)  |
| `buildinggadgets2` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `buildinggadgets2` ( |
| `butterflies` | `sunrise` | `failed` | error: mod-butterflies: declared mod dependency creature is not a Cargo dependency |
| `bwncr` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `bwncr` (lib) due to |
| `carry-on` | `sunrise` | `failed` | error[E0432]: unresolved import `mod_api::SettingKey` \| error[E0432]: unresolved imports `mod_api::AttachmentDescriptor`, `mod_api::Attachm |
| `carryon` | `sunrise` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `mod-carryon` (lib)  |
| `centered_crosshair` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `mod-centered_crossh |
| `charginggadgets` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `charginggadgets` (l |
| `chathighlight` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `mod-chathighlight`  |
| `chattimestamps` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `mod-chattimestamps` |
| `chatty` | `sunrise` | `failed` | error[E0432]: unresolved import `mod_api::SettingKey` \| error[E0053]: method `setting_changed` has an incompatible type for trait \| error[ |
| `chisel` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `horizon-chisel` (li |
| `chunksmith_bridge` | `sunrise` | `failed` | error[E0407]: method `prepare_render_buffers` is not a member of trait `Hooks` \| error[E0425]: cannot find type `VertexFormat` in this scop |
| `clickthrough` | `sunrise` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `mod-clickthrough` ( |
| `client_seed_loader` | `horizon` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `client-seed-loader` |
| `cloudglass` | `sunrise` | `failed` | error[E0463]: can't find crate for `sunrise_mod_api` \| error: rustc failed: exit status: 1 \| error: could not compile `mod-cloudglass` (li |
